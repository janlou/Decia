use std::fs;

pub const ENC_PREFIX: &str = "enc:v2:";
pub const LEGACY_PREFIX: &str = "enc:v1:";

pub fn machine_seed() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    format!("decia|{}|{}|local-vault", host.trim(), user.trim())
}

pub fn legacy_machine_seed() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    format!("nexus|{}|{}|local-vault", host.trim(), user.trim())
}

pub fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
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

pub fn vault_key() -> [u8; 32] {
    const B: &[u8] = b"Decia-app-local-vault-seed";
    let mut k0 = [0u8; 32];
    k0[..B.len()].copy_from_slice(B);
    let base = chacha20_block(&k0, 0, b"DeciaV1Nonce");
    let seed = machine_seed();
    let sb = seed.as_bytes();
    let mut key = [0u8; 32];
    for i in 0..32 {
        key[i] = if sb.is_empty() { base[i] } else { base[i] ^ sb[i % sb.len()] };
    }
    key
}

pub fn legacy_vault_key() -> [u8; 32] {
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

pub fn enc_crypt(data: &[u8]) -> Vec<u8> {
    let k = vault_key();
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

pub fn legacy_enc_crypt(data: &[u8]) -> Vec<u8> {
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

pub fn enc_encode_v(plain: &str) -> String {
    if plain.trim().is_empty() { return String::new(); }
    format!(
        "{}{}",
        ENC_PREFIX,
        enc_crypt(plain.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect::<String>()
    )
}

pub fn enc_decode_v(s: &str) -> String {
    if let Some(h) = s.strip_prefix(ENC_PREFIX) {
        let bytes: Vec<u8> = (0..h.len() / 2)
            .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0))
            .collect();
        return String::from_utf8_lossy(&enc_crypt(&bytes)).into_owned();
    }
    if let Some(h) = s.strip_prefix(LEGACY_PREFIX) {
        let bytes: Vec<u8> = (0..h.len() / 2)
            .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0))
            .collect();
        return String::from_utf8_lossy(&legacy_enc_crypt(&bytes)).into_owned();
    }
    s.to_string()
}
