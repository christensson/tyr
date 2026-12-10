//! gzip of the browser app's files: written by `build.rs` (which includes this file), read
//! back by the server for a client that does not take gzip. A member of our own making:
//! no name, no time, no extra fields, so its header is always these 10 bytes.

/// The header this module writes: deflate, no flags, no time, maximum compression,
/// unknown system.
const HEADER: [u8; 10] = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 0xff];

/// Whether a file of this name is sent compressed: text and wasm, never fonts or
/// images, which are compressed already.
pub fn compressible(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    matches!(
        ext,
        "wasm" | "js" | "css" | "html" | "svg" | "txt" | "md" | "json" | "map"
    )
}

/// `bytes` as a gzip member, at deflate's highest level.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = HEADER.to_vec();
    out.extend(miniz_oxide::deflate::compress_to_vec(bytes, 9));
    out.extend(crc32(bytes).to_le_bytes());
    out.extend((bytes.len() as u32).to_le_bytes());
    out
}

/// The bytes of a member [`gzip`] wrote.
pub fn gunzip(gz: &[u8]) -> Vec<u8> {
    let body = gz
        .get(HEADER.len()..gz.len().saturating_sub(8))
        .unwrap_or_default();
    miniz_oxide::inflate::decompress_to_vec(body).unwrap_or_default()
}

/// CRC-32 (IEEE), as gzip's trailer holds it.
fn crc32(bytes: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|n| {
        (0..8).fold(n as u32, |c, _| {
            if c & 1 == 1 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            }
        })
    });
    !bytes.iter().fold(!0u32, |c, b| {
        table[((c ^ u32::from(*b)) & 0xff) as usize] ^ (c >> 8)
    })
}
