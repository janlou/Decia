use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};

pub const ENC_PREFIX: &str = "enc:v3:";
pub const LEGACY_V2_PREFIX: &str = "enc:v2:";
pub const LEGACY_PREFIX: &str = "enc:v1:";
const KEY_FILE_NAME: &str = ".decia_vault.key";

static MASTER_KEY: OnceLock<[u8; 32]> = OnceLock::new();

fn key_file_path() -> PathBuf {
    crate::storage::data_dir().join(KEY_FILE_NAME)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{:02x}", b);
    }
    s
}

fn hex_decode(h: &str) -> Option<Vec<u8>> {
    if h.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(h.len() / 2);
    for i in 0..h.len() / 2 {
        let byte = u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()?;
        out.push(byte);
    }
    Some(out)
}

const KEYCHAIN_SERVICE: &str = "decia";
const KEYCHAIN_ACCOUNT: &str = "vault_master_v3";
const KEYCHAIN_TARGET_WIN: &str = "decia/vault_master_v3";

#[cfg(windows)]
mod os_keychain {
    use std::ffi::c_void;
    use std::ptr;

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        cred_type: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn CredReadW(target_name: *const u16, cred_type: u32, flags: u32, credential: *mut *mut CredentialW) -> i32;
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn get(target: &str) -> Option<String> {
        let wide = to_wide(target);
        let mut cred_ptr: *mut CredentialW = ptr::null_mut();
        let ok = unsafe { CredReadW(wide.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred_ptr) };
        if ok == 0 || cred_ptr.is_null() {
            return None;
        }
        let res = unsafe {
            let c = &*cred_ptr;
            if c.credential_blob.is_null() || c.credential_blob_size == 0 {
                None
            } else {
                let slice = std::slice::from_raw_parts(c.credential_blob, c.credential_blob_size as usize);
                String::from_utf8(slice.to_vec()).ok()
            }
        };
        unsafe { CredFree(cred_ptr as *mut c_void) };
        res
    }

    pub fn set(target: &str, account: &str, secret: &str) -> bool {
        let mut wide_target = to_wide(target);
        let mut wide_user = to_wide(account);
        let mut blob = secret.as_bytes().to_vec();
        let cred = CredentialW {
            flags: 0,
            cred_type: CRED_TYPE_GENERIC,
            target_name: wide_target.as_mut_ptr(),
            comment: ptr::null_mut(),
            last_written: FileTime { dw_low_date_time: 0, dw_high_date_time: 0 },
            credential_blob_size: blob.len() as u32,
            credential_blob: blob.as_mut_ptr(),
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: ptr::null_mut(),
            target_alias: ptr::null_mut(),
            user_name: wide_user.as_mut_ptr(),
        };
        unsafe { CredWriteW(&cred, 0) != 0 }
    }
}

#[cfg(target_os = "macos")]
mod os_keychain {
    use std::process::Command;

    pub fn get(target: &str) -> Option<String> {
        let out = Command::new("security")
            .args(["find-generic-password", "-s", target, "-w"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    pub fn set(target: &str, account: &str, secret: &str) -> bool {
        Command::new("security")
            .args(["add-generic-password", "-U", "-s", target, "-a", account, "-w", secret])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod os_keychain {
    use std::io::Write;
    use std::process::{Command, Stdio};

    pub fn get(target: &str) -> Option<String> {
        let out = Command::new("secret-tool")
            .args(["lookup", "service", target, "account", super::KEYCHAIN_ACCOUNT])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    pub fn set(target: &str, account: &str, secret: &str) -> bool {
        let Ok(mut child) = Command::new("secret-tool")
            .args(["store", "--label=Decia Vault Key", "service", target, "account", account])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(secret.as_bytes());
        }
        child.wait().map(|s| s.success()).unwrap_or(false)
    }
}

fn keychain_target() -> &'static str {
    if cfg!(windows) { KEYCHAIN_TARGET_WIN } else { KEYCHAIN_SERVICE }
}

fn parse_hex_key(raw: &str) -> Option<[u8; 32]> {
    let bytes = hex_decode(raw.trim())?;
    if bytes.len() == 32 {
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        Some(key)
    } else {
        None
    }
}

fn load_or_create_master_key_at(legacy_path: &PathBuf) -> [u8; 32] {
    let target = keychain_target();

    // 1. Primary source: OS Keychain (Windows Credential Manager / macOS Keychain / Secret Service).
    if let Some(raw) = os_keychain::get(target) {
        if let Some(key) = parse_hex_key(&raw) {
            // Ensure no leftover legacy copies remain in decia.db or on disk.
            crate::db::vault_key_purge();
            if legacy_path.exists() {
                let _ = fs::remove_file(legacy_path);
            }
            return key;
        }
    }

    // 2. Migrate existing key from decia.db (`vault_internal`) into OS Keychain, then DROP the table.
    if let Some(raw) = crate::db::vault_key_get() {
        if let Some(key) = parse_hex_key(&raw) {
            let hex = hex_encode(&key);
            if os_keychain::set(target, KEYCHAIN_ACCOUNT, &hex)
                && os_keychain::get(target).as_deref() == Some(hex.as_str())
            {
                crate::db::vault_key_purge();
            }
            if legacy_path.exists() {
                let _ = fs::remove_file(legacy_path);
            }
            return key;
        }
    }

    // 3. Migrate legacy `.decia_vault.key` file into OS Keychain (fallback DB only on headless Linux).
    if let Ok(raw) = fs::read_to_string(legacy_path) {
        if let Some(key) = parse_hex_key(&raw) {
            let hex = hex_encode(&key);
            let stored_kc = os_keychain::set(target, KEYCHAIN_ACCOUNT, &hex)
                && os_keychain::get(target).as_deref() == Some(hex.as_str());
            if stored_kc {
                crate::db::vault_key_purge();
                let _ = fs::remove_file(legacy_path);
            } else if crate::db::vault_key_set(&hex).is_ok() {
                let _ = fs::remove_file(legacy_path);
            }
            return key;
        }
    }

    // 4. Generate a fresh 256-bit key straight into OS Keychain (fallback DB only if headless Linux lacks keyring).
    let mut key = [0u8; 32];
    let rng = SystemRandom::new();
    if rng.fill(&mut key).is_err() {
        key = legacy_v2_vault_key();
    }
    let hex = hex_encode(&key);
    let stored_kc = os_keychain::set(target, KEYCHAIN_ACCOUNT, &hex)
        && os_keychain::get(target).as_deref() == Some(hex.as_str());
    if stored_kc {
        crate::db::vault_key_purge();
    } else {
        let _ = crate::db::vault_key_set(&hex);
    }
    key
}

fn master_key() -> [u8; 32] {
    *MASTER_KEY.get_or_init(|| load_or_create_master_key_at(&key_file_path()))
}

fn encrypt_with_key(plain: &str, key: &[u8; 32]) -> Option<String> {
    if plain.trim().is_empty() {
        return Some(String::new());
    }
    let rng = SystemRandom::new();
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rng.fill(&mut nonce_bytes).ok()?;

    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key).ok()?;
    let aead_key = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let mut in_out = plain.as_bytes().to_vec();
    aead_key
        .seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
        .ok()?;

    let mut combined = Vec::with_capacity(NONCE_LEN + in_out.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&in_out);
    Some(format!("{}{}", ENC_PREFIX, hex_encode(&combined)))
}

fn decrypt_v3_with_key(hex_payload: &str, key: &[u8; 32]) -> Option<String> {
    let raw = hex_decode(hex_payload)?;
    if raw.len() < NONCE_LEN + CHACHA20_POLY1305.tag_len() {
        return None;
    }
    let (nonce_slice, cipher_slice) = raw.split_at(NONCE_LEN);
    let mut nonce_bytes = [0u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(nonce_slice);

    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key).ok()?;
    let aead_key = LessSafeKey::new(unbound);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let mut in_out = cipher_slice.to_vec();
    let plain = aead_key
        .open_in_place(nonce, Aad::empty(), &mut in_out)
        .ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

/// Returns true if the stored secret already uses the current `enc:v3:` AEAD format.
pub fn is_current_format(s: &str) -> bool {
    s.starts_with(ENC_PREFIX)
}

pub fn enc_encode_v(plain: &str) -> String {
    if plain.trim().is_empty() {
        return String::new();
    }
    let key = master_key();
    encrypt_with_key(plain, &key).unwrap_or_default()
}

pub fn enc_decode_v(s: &str) -> String {
    if let Some(h) = s.strip_prefix(ENC_PREFIX) {
        let key = master_key();
        return decrypt_v3_with_key(h, &key).unwrap_or_default();
    }
    if let Some(h) = s.strip_prefix(LEGACY_V2_PREFIX) {
        return match hex_decode(h) {
            Some(bytes) => String::from_utf8_lossy(&legacy_v2_enc_crypt(&bytes)).into_owned(),
            None => String::new(),
        };
    }
    if let Some(h) = s.strip_prefix(LEGACY_PREFIX) {
        return match hex_decode(h) {
            Some(bytes) => String::from_utf8_lossy(&legacy_enc_crypt(&bytes)).into_owned(),
            None => String::new(),
        };
    }
    s.to_string()
}

// --- Legacy v1 & v2 decoders preserved strictly for zero-loss migration of existing API keys ---

fn legacy_v2_machine_seed() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    format!("decia|{}|{}|local-vault", host.trim(), user.trim())
}

fn legacy_machine_seed() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    format!("nexus|{}|{}|local-vault", host.trim(), user.trim())
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    const C: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];
    let mut st = [0u32; 16];
    st[..4].copy_from_slice(&C);
    for i in 0..8 {
        st[4 + i] = u32::from_le_bytes([key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]]);
    }
    st[12] = counter;
    for i in 0..3 {
        st[13 + i] = u32::from_le_bytes([nonce[4 * i], nonce[4 * i + 1], nonce[4 * i + 2], nonce[4 * i + 3]]);
    }
    fn qround(x: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
        x[a] = x[a].wrapping_add(x[b]); x[d] ^= x[a]; x[d] = x[d].rotate_left(16);
        x[c] = x[c].wrapping_add(x[d]); x[b] ^= x[c]; x[b] = x[b].rotate_left(12);
        x[a] = x[a].wrapping_add(x[b]); x[d] ^= x[a]; x[d] = x[d].rotate_left(8);
        x[c] = x[c].wrapping_add(x[d]); x[b] ^= x[c]; x[b] = x[b].rotate_left(7);
    }
    let mut w = st;
    for _ in 0..10 {
        qround(&mut w, 0, 4, 8, 12);
        qround(&mut w, 1, 5, 9, 13);
        qround(&mut w, 2, 6, 10, 14);
        qround(&mut w, 3, 7, 11, 15);
        qround(&mut w, 0, 5, 10, 15);
        qround(&mut w, 1, 6, 11, 12);
        qround(&mut w, 2, 7, 8, 13);
        qround(&mut w, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[4 * i..4 * i + 4].copy_from_slice(&w[i].wrapping_add(st[i]).to_le_bytes());
    }
    out
}

fn legacy_v2_vault_key() -> [u8; 32] {
    const B: &[u8] = b"Decia-app-local-vault-seed";
    let mut k0 = [0u8; 32];
    k0[..B.len()].copy_from_slice(B);
    let base = chacha20_block(&k0, 0, b"DeciaV1Nonce");
    let seed = legacy_v2_machine_seed();
    let sb = seed.as_bytes();
    let mut key = [0u8; 32];
    for i in 0..32 {
        key[i] = if sb.is_empty() { base[i] } else { base[i] ^ sb[i % sb.len()] };
    }
    key
}

fn legacy_vault_key() -> [u8; 32] {
    const B: &[u8] = b"Nexus-app-local-vault-seed";
    let mut k0 = [0u8; 32];
    k0[..B.len()].copy_from_slice(B);
    let base = chacha20_block(&k0, 0, b"NexusV1Nonce");
    let seed = legacy_machine_seed();
    let sb = seed.as_bytes();
    let mut key = [0u8; 32];
    for i in 0..32 {
        key[i] = if sb.is_empty() { base[i] } else { base[i] ^ sb[i % sb.len()] };
    }
    key
}

fn legacy_v2_enc_crypt(data: &[u8]) -> Vec<u8> {
    let k = legacy_v2_vault_key();
    let n: [u8; 12] = *b"DeciaV1Nonce";
    let mut out = Vec::with_capacity(data.len());
    let mut blk = [0u8; 64];
    for (i, b) in data.iter().enumerate() {
        if i % 64 == 0 {
            blk = chacha20_block(&k, (i / 64) as u32 + 1, &n);
        }
        out.push(b ^ blk[i % 64]);
    }
    out
}

fn legacy_enc_crypt(data: &[u8]) -> Vec<u8> {
    let k = legacy_vault_key();
    let n: [u8; 12] = *b"NexusV1Nonce";
    let mut out = Vec::with_capacity(data.len());
    let mut blk = [0u8; 64];
    for (i, b) in data.iter().enumerate() {
        if i % 64 == 0 {
            blk = chacha20_block(&k, (i / 64) as u32 + 1, &n);
        }
        out.push(b ^ blk[i % 64]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_roundtrip_and_unique_nonces() {
        let key = [42u8; 32];
        let a = encrypt_with_key("sk-test-12345", &key).unwrap();
        let b = encrypt_with_key("sk-test-12345", &key).unwrap();
        assert!(a.starts_with(ENC_PREFIX));
        assert!(b.starts_with(ENC_PREFIX));
        assert_ne!(a, b, "each encryption must use a fresh random nonce");
        assert_eq!(decrypt_v3_with_key(a.strip_prefix(ENC_PREFIX).unwrap(), &key).as_deref(), Some("sk-test-12345"));
        assert_eq!(decrypt_v3_with_key(b.strip_prefix(ENC_PREFIX).unwrap(), &key).as_deref(), Some("sk-test-12345"));
    }

    #[test]
    fn v3_detects_tampering() {
        let key = [7u8; 32];
        let enc = encrypt_with_key("secret-api-key", &key).unwrap();
        let mut payload = enc.strip_prefix(ENC_PREFIX).unwrap().to_string();
        // Flip the last hex nibble
        let last = if payload.ends_with('0') { '1' } else { '0' };
        payload.pop();
        payload.push(last);
        assert!(decrypt_v3_with_key(&payload, &key).is_none());
    }

    #[test]
    fn legacy_v1_and_v2_remain_decodable() {
        let plain = "legacy-sk-999";
        let v2 = format!("{}{}", LEGACY_V2_PREFIX, hex_encode(&legacy_v2_enc_crypt(plain.as_bytes())));
        assert_eq!(enc_decode_v(&v2), plain);

        let v1 = format!("{}{}", LEGACY_PREFIX, hex_encode(&legacy_enc_crypt(plain.as_bytes())));
        assert_eq!(enc_decode_v(&v1), plain);
    }

    #[test]
    fn invalid_hex_returns_empty() {
        assert!(hex_decode("abc").is_none());
        assert!(hex_decode("zz").is_none());
        assert_eq!(enc_decode_v("enc:v2:not-hex!"), "");
        assert_eq!(enc_decode_v("enc:v3:not-hex!"), "");
    }
}