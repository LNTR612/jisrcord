//! The gateway's transport compression, in both directions.
use anyhow::{bail, Context, Result};
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress};
use std::io::Write;
use zstd::stream::write as zs;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    None,
    Zlib,
    Zstd,
}

impl Kind {
    /// From the query of the address Phoenix opens. `None` when it is a format Jisr can't read.
    pub fn from_query(query: &str) -> Option<Self> {
        let get = |name: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v);
        if get("encoding").is_some_and(|e| e != "json") {
            return None;
        }
        match get("compress") {
            None => Some(Self::None),
            Some("zlib-stream") => Some(Self::Zlib),
            Some("zstd-stream") => Some(Self::Zstd),
            Some(_) => None,
        }
    }
}

pub enum Decoder {
    None,
    Zlib(Box<Decompress>, Vec<u8>),
    Zstd(Box<zs::Decoder<'static, Vec<u8>>>),
}

impl Decoder {
    pub fn new(kind: Kind) -> Result<Self> {
        Ok(match kind {
            Kind::None => Self::None,
            Kind::Zlib => Self::Zlib(Box::new(Decompress::new(true)), Vec::new()),
            Kind::Zstd => Self::Zstd(Box::new(zs::Decoder::new(Vec::new())?)),
        })
    }

    /// `None` while a zlib message is still incomplete.
    pub fn push(&mut self, data: Vec<u8>) -> Result<Option<Vec<u8>>> {
        match self {
            Self::None => Ok(Some(data)),
            Self::Zlib(stream, held) => {
                held.extend_from_slice(&data);
                if !held.ends_with(&[0, 0, 0xff, 0xff]) {
                    return Ok(None);
                }
                let input = std::mem::take(held);
                let mut out = Vec::with_capacity(input.len() * 6);
                let start = stream.total_in();
                loop {
                    let used = (stream.total_in() - start) as usize;
                    out.reserve(16 << 10);
                    stream.decompress_vec(&input[used..], &mut out, FlushDecompress::Sync)?;
                    if (stream.total_in() - start) as usize == input.len() && out.len() < out.capacity() {
                        return Ok(Some(out));
                    }
                }
            }
            Self::Zstd(decoder) => {
                decoder.write_all(&data).context("zstd")?;
                decoder.flush()?;
                Ok(Some(std::mem::take(decoder.get_mut())))
            }
        }
    }
}

pub enum Encoder {
    None,
    Zlib(Box<Compress>),
    Zstd(Box<zs::Encoder<'static, Vec<u8>>>),
}

impl Encoder {
    pub fn new(kind: Kind) -> Result<Self> {
        Ok(match kind {
            Kind::None => Self::None,
            // It only travels over loopback, so speed matters and size doesn't
            Kind::Zlib => Self::Zlib(Box::new(Compress::new(Compression::fast(), true))),
            Kind::Zstd => {
                let mut encoder = zs::Encoder::new(Vec::new(), -5)?;
                encoder.window_log(17)?;
                Self::Zstd(Box::new(encoder))
            }
        })
    }

    pub fn push(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        match self {
            Self::None => Ok(data.to_vec()),
            Self::Zlib(stream) => {
                let mut out = Vec::with_capacity(data.len() / 2 + 64);
                let start = stream.total_in();
                loop {
                    let used = (stream.total_in() - start) as usize;
                    out.reserve(16 << 10);
                    stream.compress_vec(&data[used..], &mut out, FlushCompress::Sync)?;
                    if (stream.total_in() - start) as usize == data.len() && out.len() < out.capacity() {
                        break;
                    }
                }
                if !out.ends_with(&[0, 0, 0xff, 0xff]) {
                    bail!("zlib did not flush");
                }
                Ok(out)
            }
            Self::Zstd(encoder) => {
                encoder.write_all(data)?;
                encoder.flush()?;
                Ok(std::mem::take(encoder.get_mut()))
            }
        }
    }
}

pub fn base64(bytes: &[u8]) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
}

pub fn unbase64(text: &str) -> Result<Vec<u8>> {
    Ok(base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams() {
        for kind in [Kind::None, Kind::Zlib, Kind::Zstd] {
            let (mut enc, mut dec) = (Encoder::new(kind).unwrap(), Decoder::new(kind).unwrap());
            let mut noise = 7u32;
            for len in [1usize, 50, 5000, 40_000, 3_000_000, 2] {
                let data: Vec<u8> = (0..len)
                    .map(|i| {
                        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                        if i % 3 == 0 { (noise >> 24) as u8 } else { b'a' }
                    })
                    .collect();
                let packed = enc.push(&data).unwrap();
                assert_eq!(dec.push(packed).unwrap().unwrap(), data, "{kind:?} {len}");
            }
        }
    }

    #[test]
    fn query() {
        assert_eq!(Kind::from_query("v=9&encoding=json&compress=zstd-stream"), Some(Kind::Zstd));
        assert_eq!(Kind::from_query("encoding=json"), Some(Kind::None));
        assert_eq!(Kind::from_query("encoding=etf"), None);
    }
}
