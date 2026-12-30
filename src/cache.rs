//! Zero-sidecar incremental cache stored inside PNG `tEXt` chunks.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const HASH_KEYWORD: &[u8] = b"linocut:hash";
// PNG spec guarantees `IHDR` is the first chunk with a fixed 13-byte payload:
// 8 (signature) + 4 (length) + 4 (type) + 13 (data) + 4 (CRC) = 33 bytes.
const IHDR_END_OFFSET: usize = 33;

/// Computes a length-prefixed `blake3` hex digest over all inputs and the crate version.
pub fn input_hash(parts: &[&[u8]]) -> String {
    parts
        .iter()
        .fold(
            {
                let mut h = blake3::Hasher::new();
                // Mix crate version so renderer or layout upgrades invalidate stale PNGs.
                h.update(env!("CARGO_PKG_VERSION").as_bytes());
                h
            },
            |mut hasher, part| {
                // Length-prefix each slice to prevent boundary collisions between adjacent inputs.
                hasher.update(&(part.len() as u64).to_le_bytes());
                hasher.update(part);
                hasher
            },
        )
        .finalize()
        .to_hex()
        .to_string()
}

/// Splices a `linocut:hash` `tEXt` chunk right after `IHDR`.
///
/// Placing the chunk before `IDAT` lets [`read_png_hash`] verify freshness by
/// reading only the first ~128 bytes of the file without touching pixel data so no wasting.
pub fn embed_png_hash(png: &[u8], hash: &str) -> Vec<u8> {
    if png.len() < IHDR_END_OFFSET || png[..8] != PNG_SIG || &png[12..16] != b"IHDR" {
        return png.to_vec();
    }

    let payload: Vec<u8> = HASH_KEYWORD
        .iter()
        .chain(std::iter::once(&0u8))
        .chain(hash.as_bytes())
        .copied()
        .collect();

    let chunk_type = *b"tEXt";
    let mut crc = crc32fast::Hasher::new();
    crc.update(&chunk_type);
    crc.update(&payload);

    let mut out = Vec::with_capacity(png.len() + 12 + payload.len());
    out.extend_from_slice(&png[..IHDR_END_OFFSET]);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(&payload);
    out.extend_from_slice(&crc.finalize().to_be_bytes());
    out.extend_from_slice(&png[IHDR_END_OFFSET..]);
    out
}

/// Reads the `linocut:hash` `tEXt` chunk from a PNG file without decoding pixels.
pub fn read_png_hash(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut sig = [0u8; 8];
    file.read_exact(&mut sig).ok()?;
    (sig == PNG_SIG).then_some(())?;

    std::iter::from_fn(|| next_chunk(&mut file))
        .take_while(|step| !matches!(step, ChunkStep::Stop))
        .find_map(|step| match step {
            ChunkStep::Hash(h) => Some(h),
            ChunkStep::Skip | ChunkStep::Stop => None,
        })
}

enum ChunkStep {
    Hash(String),
    Skip,
    Stop,
}

fn next_chunk(file: &mut File) -> Option<ChunkStep> {
    let mut header = [0u8; 8];
    file.read_exact(&mut header).ok()?;
    let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as u64;
    let kind = &header[4..8];

    // Stop once pixel data begins; `embed_png_hash` always inserts before `IDAT`.
    if kind == b"IDAT" || kind == b"IEND" {
        return Some(ChunkStep::Stop);
    }

    if kind == b"tEXt" && len <= 256 {
        let mut data = vec![0u8; len as usize];
        file.read_exact(&mut data).ok()?;
        file.seek(SeekFrom::Current(4)).ok()?;
        let found = data
            .strip_prefix(HASH_KEYWORD)
            .and_then(|rest| rest.strip_prefix(&[0]))
            .and_then(|val| std::str::from_utf8(val).ok())
            .map(str::to_owned);
        return Some(found.map_or(ChunkStep::Skip, ChunkStep::Hash));
    }

    file.seek(SeekFrom::Current(len as i64 + 4)).ok()?;
    Some(ChunkStep::Skip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_png() -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&PNG_SIG);
        buf.extend_from_slice(&13u32.to_be_bytes());
        buf.extend_from_slice(b"IHDR");
        buf.extend_from_slice(&[0u8; 13]);
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(b"IEND");
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf
    }

    #[test]
    fn roundtrips_hash_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("card.png");
        let digest = input_hash(&[b"template", b"payload"]);
        std::fs::write(&path, embed_png_hash(&minimal_png(), &digest)).unwrap();

        assert_eq!(read_png_hash(&path).as_deref(), Some(digest.as_str()));
    }
}
