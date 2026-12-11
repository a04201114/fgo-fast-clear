//! Offline imports only. The caller chooses a regional catalog and a local profile.
mod chaldea;
mod manual;
mod portable;
mod selected;
pub use portable::export_box;
mod top;
pub use manual::{manual_box, ManualBox, ManualEquip, ManualServant};
pub use selected::{selected, Format};

use anyhow::{anyhow, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use fgo_domain::*;
use flate2::read::{DeflateDecoder, MultiGzDecoder, ZlibDecoder};
use percent_encoding::percent_decode_str;
use serde_json::{Map, Value};
use std::io::Read;

const MAX_BYTES: usize = 128 * 1024 * 1024;
type Object = Map<String, Value>;

fn number(v: &Value) -> Result<u64> {
    v.as_u64()
        .or_else(|| v.as_str()?.trim().parse().ok())
        .context("expected a nonnegative integer or integer string")
}
fn small(v: &Value) -> Result<u32> {
    Ok(number(v)?.try_into()?)
}
fn field(row: &Object, key: &str) -> Result<Field<u32>> {
    match row.get(key).filter(|v| !v.is_null()) {
        Some(v) => Ok(Field::Actual(small(v).with_context(|| key.to_owned())?)),
        None => Ok(Field::Missing),
    }
}
fn required(row: &Object, key: &str) -> Result<u64> {
    number(row.get(key).with_context(|| format!("missing {key}"))?).with_context(|| key.to_owned())
}
fn inflated(reader: impl Read) -> Result<Vec<u8>> {
    bounded_read(reader, MAX_BYTES)
}
fn bounded_read(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut result)?;
    ensure!(result.len() <= limit, "decoded input is too large");
    Ok(result)
}
fn parse_text(text: &str, region: Region) -> Result<Value> {
    let text = text.trim().trim_start_matches('\u{feff}').trim();
    if text.starts_with('{') {
        return Ok(serde_json::from_str(text)?);
    }
    ensure!(
        matches!(region, Region::TW | Region::CN),
        "expected a JSON object"
    );
    let decoded = percent_decode_str(text).decode_utf8()?;
    let bytes = STANDARD.decode(decoded.trim())?;
    Ok(serde_json::from_str(std::str::from_utf8(&bytes)?.trim())?)
}
fn decode(bytes: &[u8], region: Region) -> Result<Value> {
    ensure!(bytes.len() <= MAX_BYTES, "input is too large");
    // Do not trim arbitrary compressed bytes: whitespace bytes can terminate a DEFLATE stream.
    let plain = if bytes.starts_with(&[0x1f, 0x8b]) {
        inflated(MultiGzDecoder::new(bytes))?
    } else {
        if let Ok(s) = std::str::from_utf8(bytes) {
            let t = s.trim().trim_start_matches('\u{feff}').trim();
            if t.starts_with('{') {
                return parse_text(s, region);
            }
            if matches!(region, Region::CN | Region::TW) {
                if let Ok(json) = parse_text(s, region) {
                    return Ok(json);
                }
            }
        }
        if bytes.len() > 1
            && bytes[0] & 15 == 8
            && u16::from_be_bytes([bytes[0], bytes[1]]).is_multiple_of(31)
        {
            // A raw stream can coincidentally have the same first two bytes as zlib.
            inflated(ZlibDecoder::new(bytes)).or_else(|_| inflated(DeflateDecoder::new(bytes)))?
        } else {
            inflated(DeflateDecoder::new(bytes)).context("invalid JSON or compressed payload")?
        }
    };
    parse_text(std::str::from_utf8(&plain)?, region)
}
/// Decode a user-selected JSON export (plain UTF-8 with optional BOM, gzip/zlib/deflate,
/// or TW/CN percent-encoded base64) without requiring a region ahead of time.
pub fn decode_document(bytes: &[u8]) -> Result<Value> {
    decode(bytes, Region::TW)
}
/// A Chaldea backup may contain multiple users. None selects its curUserKey.
pub fn import_bytes(
    bytes: &[u8],
    game: &GameData,
    profile: &str,
    user_index: Option<usize>,
) -> Result<PlayerSnapshot> {
    ensure!(
        !profile.trim().is_empty(),
        "a local profile name is required"
    );
    let root = decode(bytes, game.region)?;
    if root.get("users").is_some() || root.get("version").is_some() && root.get("cache").is_none() {
        return chaldea::import(&root, game, profile, user_index);
    }
    ensure!(
        user_index.is_none(),
        "user index is only valid for a Chaldea backup"
    );
    top::import(&root, game, profile)
}
pub fn import_paste(
    text: &str,
    game: &GameData,
    profile: &str,
    user_index: Option<usize>,
) -> Result<PlayerSnapshot> {
    import_bytes(text.as_bytes(), game, profile, user_index)
}
fn numbers(v: &Value) -> Result<Vec<u32>> {
    v.as_array()
        .ok_or_else(|| anyhow!("expected an integer array"))?
        .iter()
        .map(small)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expanded_size_is_bounded_even_for_tiny_compressed_inputs() {
        use std::io::Write;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&[0; 8192]).unwrap();
        let compressed = encoder.finish().unwrap();
        assert!(compressed.len() < 1024);
        assert!(bounded_read(MultiGzDecoder::new(compressed.as_slice()), 8191).is_err());
        assert_eq!(
            bounded_read(MultiGzDecoder::new(compressed.as_slice()), 8192)
                .unwrap()
                .len(),
            8192
        );
    }
}
