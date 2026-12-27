//! WebSocket framing, just enough to read, change and forward messages.
use anyhow::{bail, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const TEXT: u8 = 1;
pub const BINARY: u8 = 2;
pub const CLOSE: u8 = 8;

const MAX_MESSAGE: usize = 256 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub opcode: u8,
    pub data: Vec<u8>,
}

/// Reads whole messages. Control frames come through on their own, even between fragments.
pub struct Reader<R> {
    io: R,
    partial: Option<Message>,
}

impl<R: AsyncRead + Unpin> Reader<R> {
    pub fn new(io: R) -> Self {
        Self { io, partial: None }
    }

    pub async fn next(&mut self) -> Result<Message> {
        loop {
            let mut head = [0; 2];
            self.io.read_exact(&mut head).await?;
            if head[0] & 0x70 != 0 {
                bail!("a WebSocket extension nobody agreed on");
            }
            let (fin, opcode, masked) = (head[0] & 0x80 != 0, head[0] & 0xf, head[1] & 0x80 != 0);
            let len = match head[1] & 0x7f {
                126 => self.io.read_u16().await? as u64,
                127 => self.io.read_u64().await?,
                n => n as u64,
            };
            let held = self.partial.as_ref().map_or(0, |m| m.data.len()) as u64;
            if len.saturating_add(held) > MAX_MESSAGE as u64 {
                bail!("a WebSocket message of {len} bytes");
            }
            let mut mask = [0; 4];
            if masked {
                self.io.read_exact(&mut mask).await?;
            }
            let mut data = vec![0; len as usize];
            self.io.read_exact(&mut data).await?;
            if masked {
                apply_mask(&mut data, mask);
            }
            if opcode >= 8 {
                return Ok(Message { opcode, data });
            }
            let whole = match (opcode, self.partial.take()) {
                (0, Some(mut message)) => {
                    message.data.extend_from_slice(&data);
                    message
                }
                (0, None) => bail!("a continuation of nothing"),
                (_, Some(_)) => bail!("a new message inside another"),
                (_, None) => Message { opcode, data },
            };
            if fin {
                return Ok(whole);
            }
            self.partial = Some(whole);
        }
    }
}

fn apply_mask(data: &mut [u8], mask: [u8; 4]) {
    for (i, byte) in data.iter_mut().enumerate() {
        *byte ^= mask[i & 3];
    }
}

fn random_mask() -> [u8; 4] {
    use std::hash::{BuildHasher, Hasher};
    // Randomly keyed per call by the standard library
    (std::collections::hash_map::RandomState::new().build_hasher().finish() as u32).to_ne_bytes()
}

pub async fn write<W: AsyncWrite + Unpin>(io: &mut W, message: &Message, masked: bool) -> Result<()> {
    let mut out = Vec::with_capacity(message.data.len() + 14);
    out.push(0x80 | message.opcode);
    let bit = if masked { 0x80 } else { 0 };
    match message.data.len() {
        n if n < 126 => out.push(bit | n as u8),
        n if n <= 0xffff => {
            out.push(bit | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(bit | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    if masked {
        let mask = random_mask();
        out.extend_from_slice(&mask);
        let start = out.len();
        out.extend_from_slice(&message.data);
        apply_mask(&mut out[start..], mask);
    } else {
        out.extend_from_slice(&message.data);
    }
    io.write_all(&out).await?;
    io.flush().await?;
    Ok(())
}

pub fn accept_key(key: &str) -> String {
    use base64::Engine;
    use sha1::Digest;
    let mut hash = sha1::Sha1::new();
    hash.update(key.as_bytes());
    hash.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64::engine::general_purpose::STANDARD.encode(hash.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn round_trip(len: usize, masked: bool) {
        let message = Message { opcode: BINARY, data: (0..len).map(|i| i as u8).collect() };
        let (mut a, b) = tokio::io::duplex(1 << 20);
        write(&mut a, &message, masked).await.unwrap();
        assert_eq!(Reader::new(b).next().await.unwrap(), message);
    }

    #[tokio::test]
    async fn sizes() {
        for len in [0, 1, 125, 126, 65535, 65536, 200_000] {
            round_trip(len, false).await;
            round_trip(len, true).await;
        }
    }

    #[tokio::test]
    async fn fragments_with_a_ping_between() {
        let bytes: &[u8] = &[0x01, 2, b'h', b'e', 0x89, 0, 0x80, 1, b'y'];
        let mut reader = Reader::new(bytes);
        assert_eq!(reader.next().await.unwrap().opcode, 9);
        assert_eq!(reader.next().await.unwrap(), Message { opcode: TEXT, data: b"hey".to_vec() });
    }

    #[test]
    fn accept() {
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }
}
