use axum::{
    body::Body,
    extract::Query,
    http::{header, StatusCode},
    response::Response,
    Json,
};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug)]
struct MeshData {
    positions: Vec<f32>, // flat [x,y,z, ...] (3 floats per vertex, 3 vertices per triangle)
    normals: Vec<f32>,   // flat [nx,ny,nz, ...]
}

fn compute_face_normals(positions: &[f32]) -> Vec<f32> {
    let mut normals = Vec::with_capacity(positions.len());
    for tri in positions.chunks_exact(9) {
        let ax = tri[0];
        let ay = tri[1];
        let az = tri[2];
        let bx = tri[3];
        let by = tri[4];
        let bz = tri[5];
        let cx = tri[6];
        let cy = tri[7];
        let cz = tri[8];

        let ux = bx - ax;
        let uy = by - ay;
        let uz = bz - az;
        let vx = cx - ax;
        let vy = cy - ay;
        let vz = cz - az;

        let mut nx = uy * vz - uz * vy;
        let mut ny = uz * vx - ux * vz;
        let mut nz = ux * vy - uy * vx;
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len > 1e-8 {
            nx /= len;
            ny /= len;
            nz /= len;
        } else {
            nx = 0.0;
            ny = 1.0;
            nz = 0.0;
        }
        for _ in 0..3 {
            normals.push(nx);
            normals.push(ny);
            normals.push(nz);
        }
    }
    normals
}

fn normalize_mesh(mut mesh: MeshData) -> MeshData {
    if mesh.positions.is_empty() {
        return mesh;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut max_z = f32::NEG_INFINITY;

    for v in mesh.positions.chunks_exact(3) {
        if v[0] < min_x { min_x = v[0]; }
        if v[1] < min_y { min_y = v[1]; }
        if v[2] < min_z { min_z = v[2]; }
        if v[0] > max_x { max_x = v[0]; }
        if v[1] > max_y { max_y = v[1]; }
        if v[2] > max_z { max_z = v[2]; }
    }

    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;
    let cz = (min_z + max_z) * 0.5;
    let dx = max_x - min_x;
    let dy = max_y - min_y;
    let dz = max_z - min_z;
    let max_dim = dx.max(dy).max(dz);
    let scale = if max_dim > 1e-6 { 2.0 / max_dim } else { 1.0 };

    for v in mesh.positions.chunks_exact_mut(3) {
        v[0] = (v[0] - cx) * scale;
        v[1] = (v[1] - cy) * scale;
        v[2] = (v[2] - cz) * scale;
    }

    if mesh.normals.len() != mesh.positions.len() {
        mesh.normals = compute_face_normals(&mesh.positions);
    }
    mesh
}

fn parse_stl(bytes: &[u8]) -> Result<MeshData, String> {
    // Check if binary STL: 80-byte header + u32 triangle_count + 50 * triangle_count
    if bytes.len() >= 84 {
        let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        let expected_len = 84usize.saturating_add(tri_count.saturating_mul(50));
        let is_ascii = bytes.starts_with(b"solid") && expected_len != bytes.len();
        if !is_ascii && expected_len <= bytes.len() && tri_count > 0 {
            let capped = tri_count.min(200_000);
            let mut positions = Vec::with_capacity(capped * 9);
            let mut normals = Vec::with_capacity(capped * 9);
            for i in 0..capped {
                let off = 84 + i * 50;
                let read_f32 = |o: usize| {
                    f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
                };
                let nx = read_f32(off);
                let ny = read_f32(off + 4);
                let nz = read_f32(off + 8);
                for k in 0..3 {
                    let vo = off + 12 + k * 12;
                    positions.push(read_f32(vo));
                    positions.push(read_f32(vo + 4));
                    positions.push(read_f32(vo + 8));
                    normals.push(nx);
                    normals.push(ny);
                    normals.push(nz);
                }
            }
            // If all normals in binary STL are zero, recompute
            let any_nonzero = normals.iter().any(|&n| n.abs() > 1e-6);
            if !any_nonzero {
                normals = compute_face_normals(&positions);
            }
            return Ok(MeshData { positions, normals });
        }
    }

    // ASCII STL
    let text = String::from_utf8_lossy(bytes);
    let mut positions = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("vertex ") {
            let coords: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            if coords.len() >= 3 {
                positions.push(coords[0]);
                positions.push(coords[1]);
                positions.push(coords[2]);
            }
        }
    }
    if positions.len() < 9 {
        return Err("Empty or invalid STL file".to_string());
    }
    let rem = positions.len() % 9;
    if rem != 0 {
        positions.truncate(positions.len() - rem);
    }
    let normals = compute_face_normals(&positions);
    Ok(MeshData { positions, normals })
}

fn parse_obj(bytes: &[u8]) -> Result<MeshData, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut vnorms: Vec<[f32; 3]> = Vec::new();
    let mut positions: Vec<f32> = Vec::new();
    let mut normals: Vec<f32> = Vec::new();
    let mut has_all_normals = true;

    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("v ") {
            let c: Vec<f32> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if c.len() >= 3 {
                verts.push([c[0], c[1], c[2]]);
            }
        } else if let Some(rest) = t.strip_prefix("vn ") {
            let c: Vec<f32> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if c.len() >= 3 {
                vnorms.push([c[0], c[1], c[2]]);
            }
        } else if let Some(rest) = t.strip_prefix("f ") {
            let mut face_v: Vec<(usize, Option<usize>)> = Vec::new();
            for tok in rest.split_whitespace() {
                let parts: Vec<&str> = tok.split('/').collect();
                if let Ok(vi_raw) = parts[0].parse::<isize>() {
                    let vi = if vi_raw > 0 {
                        (vi_raw - 1) as usize
                    } else {
                        verts.len().saturating_sub((-vi_raw) as usize)
                    };
                    let ni = if parts.len() >= 3 && !parts[2].is_empty() {
                        parts[2].parse::<isize>().ok().map(|n_raw| {
                            if n_raw > 0 {
                                (n_raw - 1) as usize
                            } else {
                                vnorms.len().saturating_sub((-n_raw) as usize)
                            }
                        })
                    } else {
                        None
                    };
                    if vi < verts.len() {
                        face_v.push((vi, ni));
                    }
                }
            }
            if face_v.len() >= 3 {
                for i in 1..(face_v.len() - 1) {
                    for &(vi, ni_opt) in &[face_v[0], face_v[i], face_v[i + 1]] {
                        let p = verts[vi];
                        positions.extend_from_slice(&p);
                        if let Some(ni) = ni_opt.filter(|&n| n < vnorms.len()) {
                            normals.extend_from_slice(&vnorms[ni]);
                        } else {
                            has_all_normals = false;
                        }
                    }
                }
            }
        }
    }

    if positions.is_empty() {
        return Err("Empty or invalid OBJ file".to_string());
    }
    if !has_all_normals || normals.len() != positions.len() {
        normals = compute_face_normals(&positions);
    }
    Ok(MeshData { positions, normals })
}

fn parse_ply(bytes: &[u8]) -> Result<MeshData, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines();
    let mut vert_count = 0usize;
    let mut face_count = 0usize;
    let mut in_header = true;
    let mut is_ascii = false;

    for line in lines.by_ref() {
        let t = line.trim();
        if t.starts_with("format ascii") {
            is_ascii = true;
        } else if let Some(rest) = t.strip_prefix("element vertex ") {
            vert_count = rest.trim().parse().unwrap_or(0);
        } else if let Some(rest) = t.strip_prefix("element face ") {
            face_count = rest.trim().parse().unwrap_or(0);
        } else if t == "end_header" {
            in_header = false;
            break;
        }
    }
    if in_header || !is_ascii {
        return Err("Only ASCII PLY preview is supported".to_string());
    }
    let mut verts: Vec<[f32; 3]> = Vec::with_capacity(vert_count);
    for _ in 0..vert_count {
        if let Some(line) = lines.next() {
            let c: Vec<f32> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if c.len() >= 3 {
                verts.push([c[0], c[1], c[2]]);
            }
        }
    }
    let mut positions = Vec::new();
    for _ in 0..face_count {
        if let Some(line) = lines.next() {
            let idx: Vec<usize> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if idx.len() >= 4 {
                let n = idx[0].min(idx.len() - 1);
                if n >= 3 {
                    for i in 1..(n - 1) {
                        for &vi in &[idx[1], idx[1 + i], idx[2 + i]] {
                            if vi < verts.len() {
                                positions.extend_from_slice(&verts[vi]);
                            }
                        }
                    }
                }
            }
        }
    }
    if positions.is_empty() {
        return Err("Empty PLY mesh".to_string());
    }
    let normals = compute_face_normals(&positions);
    Ok(MeshData { positions, normals })
}

fn gltf_read_accessor_vec3(
    gltf: &serde_json::Value,
    bin: &[u8],
    acc_idx: usize,
) -> Option<Vec<[f32; 3]>> {
    let acc = gltf.get("accessors")?.get(acc_idx)?;
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = gltf.get("bufferViews")?.get(bv_idx)?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count")?.as_u64()? as usize;
    let comp_type = acc.get("componentType")?.as_u64()?;
    if comp_type != 5126 {
        return None; // FLOAT
    }
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(12) as usize;
    let start = bv_off + acc_off;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = start + i * stride;
        if o + 12 > bin.len() {
            break;
        }
        let x = f32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]);
        let y = f32::from_le_bytes([bin[o + 4], bin[o + 5], bin[o + 6], bin[o + 7]]);
        let z = f32::from_le_bytes([bin[o + 8], bin[o + 9], bin[o + 10], bin[o + 11]]);
        out.push([x, y, z]);
    }
    Some(out)
}

fn gltf_read_indices(gltf: &serde_json::Value, bin: &[u8], acc_idx: usize) -> Option<Vec<usize>> {
    let acc = gltf.get("accessors")?.get(acc_idx)?;
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = gltf.get("bufferViews")?.get(bv_idx)?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count")?.as_u64()? as usize;
    let comp_type = acc.get("componentType")?.as_u64()?;
    let start = bv_off + acc_off;
    let mut out = Vec::with_capacity(count);
    match comp_type {
        5121 => {
            // UNSIGNED_BYTE
            for i in 0..count {
                if start + i >= bin.len() { break; }
                out.push(bin[start + i] as usize);
            }
        }
        5123 => {
            // UNSIGNED_SHORT
            for i in 0..count {
                let o = start + i * 2;
                if o + 2 > bin.len() { break; }
                out.push(u16::from_le_bytes([bin[o], bin[o + 1]]) as usize);
            }
        }
        5125 => {
            // UNSIGNED_INT
            for i in 0..count {
                let o = start + i * 4;
                if o + 4 > bin.len() { break; }
                out.push(u32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]) as usize);
            }
        }
        _ => return None,
    }
    Some(out)
}

fn parse_gltf_parts(gltf: &serde_json::Value, bin: &[u8]) -> Result<MeshData, String> {
    let meshes = gltf
        .get("meshes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "No meshes in glTF/GLB".to_string())?;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut all_have_normals = true;

    for mesh in meshes {
        let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array()) else {
            continue;
        };
        for prim in prims {
            let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
            if mode != 4 {
                continue; // TRIANGLES only
            }
            let Some(pos_acc) = prim
                .get("attributes")
                .and_then(|a| a.get("POSITION"))
                .and_then(|v| v.as_u64())
            else {
                continue;
            };
            let Some(verts) = gltf_read_accessor_vec3(gltf, bin, pos_acc as usize) else {
                continue;
            };
            let vnorms = prim
                .get("attributes")
                .and_then(|a| a.get("NORMAL"))
                .and_then(|v| v.as_u64())
                .and_then(|idx| gltf_read_accessor_vec3(gltf, bin, idx as usize));

            if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_u64()) {
                if let Some(indices) = gltf_read_indices(gltf, bin, idx_acc as usize) {
                    for tri in indices.chunks_exact(3) {
                        for &vi in tri {
                            if vi < verts.len() {
                                positions.extend_from_slice(&verts[vi]);
                                if let Some(ref ns) = vnorms {
                                    if vi < ns.len() {
                                        normals.extend_from_slice(&ns[vi]);
                                    } else {
                                        all_have_normals = false;
                                    }
                                } else {
                                    all_have_normals = false;
                                }
                            }
                        }
                    }
                }
            } else {
                for tri in (0..verts.len()).collect::<Vec<_>>().chunks_exact(3) {
                    for &vi in tri {
                        positions.extend_from_slice(&verts[vi]);
                        if let Some(ref ns) = vnorms {
                            if vi < ns.len() {
                                normals.extend_from_slice(&ns[vi]);
                            } else {
                                all_have_normals = false;
                            }
                        } else {
                            all_have_normals = false;
                        }
                    }
                }
            }
        }
    }

    if positions.is_empty() {
        return Err("No triangle geometry found in GLB/glTF".to_string());
    }
    if !all_have_normals || normals.len() != positions.len() {
        normals = compute_face_normals(&positions);
    }
    Ok(MeshData { positions, normals })
}

fn parse_glb(bytes: &[u8]) -> Result<MeshData, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"glTF" {
        return Err("Invalid GLB header".to_string());
    }
    let mut offset = 12usize;
    let mut json_bytes: Option<&[u8]> = None;
    let mut bin_bytes: Option<&[u8]> = None;

    while offset + 8 <= bytes.len() {
        let chunk_len = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let chunk_type = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start.saturating_add(chunk_len).min(bytes.len());
        if chunk_type == b"JSON" {
            json_bytes = Some(&bytes[data_start..data_end]);
        } else if chunk_type == b"BIN\0" {
            bin_bytes = Some(&bytes[data_start..data_end]);
        }
        offset = data_end;
    }

    let j_bytes = json_bytes.ok_or_else(|| "Missing JSON chunk in GLB".to_string())?;
    let gltf: serde_json::Value =
        serde_json::from_slice(j_bytes).map_err(|e| format!("Invalid GLB JSON: {}", e))?;
    parse_gltf_parts(&gltf, bin_bytes.unwrap_or(&[]))
}

fn resolve_exported_path(q: &HashMap<String, String>) -> Option<std::path::PathBuf> {
    if let Some(id) = q.get("id").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if let Some(fp) = crate::db::get_session_exported_file_path(id) {
            let p = std::path::PathBuf::from(&fp);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Some(path_str) = q.get("path").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let p = std::path::PathBuf::from(path_str);
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        if crate::exported_files::is_allowed_preview_ext(ext) && p.is_file() {
            return Some(p);
        }
    }
    None
}

fn content_type_for_ext(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "tif" | "tiff" => "image/tiff",
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "application/octet-stream",
    }
}

pub async fn raw_exported_file_handler(Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(path) = resolve_exported_path(&q) else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from("File not found"))
            .unwrap();
    };
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from("Failed to read file"))
            .unwrap();
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let ctype = content_type_for_ext(ext);
    let mut b = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ctype)
        .header(header::CACHE_CONTROL, "no-store");
    if ctype == "application/pdf" {
        b = b.header(header::CONTENT_DISPOSITION, "inline");
    }
    b.body(Body::from(bytes)).unwrap()
}

pub async fn model3d_mesh_handler(
    Query(q): Query<HashMap<String, String>>,
) -> Json<serde_json::Value> {
    let Some(path) = resolve_exported_path(&q) else {
        return Json(serde_json::json!({ "ok": false, "error": "File not found" }));
    };
    let ext = Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let Ok(bytes) = tokio::fs::read(&path).await else {
        return Json(serde_json::json!({ "ok": false, "error": "Failed to read 3D file" }));
    };

    let parsed = match ext.as_str() {
        "stl" => parse_stl(&bytes),
        "obj" => parse_obj(&bytes),
        "ply" => parse_ply(&bytes),
        "glb" => parse_glb(&bytes),
        "gltf" => {
            match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(gltf) => {
                    // Support external .bin in same dir if uri is relative
                    let mut bin_data: Vec<u8> = Vec::new();
                    if let Some(uri) = gltf
                        .get("buffers")
                        .and_then(|b| b.get(0))
                        .and_then(|b| b.get("uri"))
                        .and_then(|u| u.as_str())
                    {
                        if !uri.starts_with("data:") {
                            if let Some(parent) = path.parent() {
                                let bin_path = parent.join(uri);
                                if let Ok(b) = std::fs::read(bin_path) {
                                    bin_data = b;
                                }
                            }
                        }
                    }
                    parse_gltf_parts(&gltf, &bin_data)
                }
                Err(e) => Err(format!("Invalid glTF JSON: {}", e)),
            }
        }
        _ => Err(format!("Interactive 3D preview is not supported for .{} files", ext)),
    };

    match parsed {
        Ok(mesh) => {
            let norm = normalize_mesh(mesh);
            let tri_count = norm.positions.len() / 9;
            // Round to 4 decimals to keep JSON payload lightweight
            let pos: Vec<f32> = norm
                .positions
                .into_iter()
                .map(|v| (v * 10000.0).round() / 10000.0)
                .collect();
            let nrm: Vec<f32> = norm
                .normals
                .into_iter()
                .map(|v| (v * 10000.0).round() / 10000.0)
                .collect();
            Json(serde_json::json!({
                "ok": true,
                "format": ext,
                "triangles": tri_count,
                "positions": pos,
                "normals": nrm
            }))
        }
        Err(e) => Json(serde_json::json!({ "ok": false, "format": ext, "error": e })),
    }
}

pub async fn project_file_text_handler(
    Query(q): Query<HashMap<String, String>>,
) -> Json<serde_json::Value> {
    let sid = q.get("session_id").map(|s| s.as_str());
    let path_str = q.get("path").map(|s| s.as_str()).unwrap_or("");
    let name_str = q.get("name").map(|s| s.as_str()).unwrap_or("");

    let Some(resolved) = crate::platform::resolve_file_in_session_project(sid, name_str, path_str) else {
        return Json(serde_json::json!({ "ok": false, "error": "File not found" }));
    };

    const MAX_BYTES: u64 = 512 * 1024;
    let Ok(meta) = tokio::fs::metadata(&resolved).await else {
        return Json(serde_json::json!({ "ok": false, "error": "Cannot read file metadata" }));
    };
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Json(serde_json::json!({ "ok": false, "error": "File is too large for inline text preview" }));
    }

    let Ok(bytes) = tokio::fs::read(&resolved).await else {
        return Json(serde_json::json!({ "ok": false, "error": "Failed to read file" }));
    };
    if bytes.contains(&0) {
        return Json(serde_json::json!({ "ok": false, "error": "Binary file cannot be previewed as text" }));
    }
    let Ok(content) = String::from_utf8(bytes) else {
        return Json(serde_json::json!({ "ok": false, "error": "Non-UTF8 file cannot be previewed as text" }));
    };
    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let name = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();

    Json(serde_json::json!({
        "ok": true,
        "path": resolved.to_string_lossy().to_string(),
        "name": name,
        "ext": ext,
        "size": meta.len(),
        "content": content
    }))
}
