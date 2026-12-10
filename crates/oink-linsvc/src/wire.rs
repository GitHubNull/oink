//! Local pre-login socket protocol (`/run/oink/prelogin.sock`).
//!
//! Same binary framing discipline as `oink-winsvc::backend_launch`: a version
//! magic, a command byte, little-endian lengths, and no paths or executable
//! arguments accepted from the peer. Stream frames carry a u32 LE payload length
//! before the magic; callers authenticate the peer via `SO_PEERCRED`.

use crate::policy::{MAX_SNAPSHOT_BYTES, OwnerView, SnapshotFile, validate_snapshot};
use std::io;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const MAGIC: &[u8; 4] = b"OPL1";
const MAX_ERROR: usize = 1024;
const MAX_SNAPSHOT_FRAME: usize = 6 + SnapshotFile::ALL.len() * 5 + MAX_SNAPSHOT_BYTES;
pub const MAX_FRAME: usize = MAX_SNAPSHOT_FRAME;
const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    Status,
    Release,
    Snapshot {
        files: Vec<(SnapshotFile, Vec<u8>)>,
    },
    State {
        enabled: bool,
        owner: OwnerView,
        snapshot: bool,
    },
    Failed {
        error: String,
    },
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid pre-login frame")
}

impl Frame {
    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        match self {
            Self::Status => out.push(0),
            Self::Release => out.push(1),
            Self::Snapshot { files } => {
                validate_snapshot(files).map_err(|_| invalid())?;
                out.push(2);
                out.push(files.len() as u8);
                for (file, bytes) in files {
                    out.push(*file as u8);
                    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                    out.extend_from_slice(bytes);
                }
            }
            Self::State {
                enabled,
                owner,
                snapshot,
            } => {
                out.push(3);
                out.push(u8::from(*enabled));
                out.push(*owner as u8);
                out.push(u8::from(*snapshot));
            }
            Self::Failed { error } => {
                if error.len() > MAX_ERROR {
                    return Err(invalid());
                }
                out.push(4);
                out.extend_from_slice(&(error.len() as u32).to_le_bytes());
                out.extend_from_slice(error.as_bytes());
            }
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() > MAX_FRAME || bytes.len() < 5 || &bytes[..4] != MAGIC {
            return Err(invalid());
        }
        let number = |offset: usize| -> io::Result<u32> {
            Ok(u32::from_le_bytes(
                bytes
                    .get(offset..offset + 4)
                    .ok_or_else(invalid)?
                    .try_into()
                    .map_err(|_| invalid())?,
            ))
        };
        match bytes[4] {
            0 if bytes.len() == 5 => Ok(Self::Status),
            1 if bytes.len() == 5 => Ok(Self::Release),
            2 if bytes.len() >= 6 => {
                let count = usize::from(bytes[5]);
                let mut offset = 6;
                let mut files = Vec::with_capacity(count.min(SnapshotFile::ALL.len()));
                for _ in 0..count {
                    let file = SnapshotFile::from_id(*bytes.get(offset).ok_or_else(invalid)?).ok_or_else(invalid)?;
                    let len = number(offset + 1)? as usize;
                    offset += 5;
                    if len > file.max_bytes() || len > bytes.len() - offset {
                        return Err(invalid());
                    }
                    files.push((file, bytes[offset..offset + len].to_vec()));
                    offset += len;
                }
                if offset != bytes.len() {
                    return Err(invalid());
                }
                validate_snapshot(&files).map_err(|_| invalid())?;
                Ok(Self::Snapshot { files })
            }
            3 if bytes.len() == 8 => {
                let flag = |b: u8| match b {
                    0 => Ok(false),
                    1 => Ok(true),
                    _ => Err(invalid()),
                };
                Ok(Self::State {
                    enabled: flag(bytes[5])?,
                    owner: OwnerView::from_id(bytes[6]).ok_or_else(invalid)?,
                    snapshot: flag(bytes[7])?,
                })
            }
            4 => {
                let len = number(5)? as usize;
                if len > MAX_ERROR || bytes.len() != 9 + len {
                    return Err(invalid());
                }
                Ok(Self::Failed {
                    error: std::str::from_utf8(&bytes[9..]).map_err(|_| invalid())?.to_owned(),
                })
            }
            _ => Err(invalid()),
        }
    }
}

pub async fn write_frame<W: AsyncWrite + Unpin>(stream: &mut W, frame: &Frame) -> io::Result<()> {
    let payload = frame.encode()?;
    if payload.len() > MAX_FRAME {
        return Err(invalid());
    }
    tokio::time::timeout(IO_TIMEOUT, async {
        stream.write_u32_le(payload.len() as u32).await?;
        stream.write_all(&payload).await?;
        stream.flush().await
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pre-login socket write timed out"))?
}

pub async fn read_frame<R: AsyncRead + Unpin>(stream: &mut R) -> io::Result<Frame> {
    tokio::time::timeout(IO_TIMEOUT, async {
        let len = stream.read_u32_le().await? as usize;
        if len > MAX_FRAME {
            return Err(invalid());
        }
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).await?;
        Frame::decode(&payload)
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pre-login socket read timed out"))?
}

/// One request/response exchange with the supervisor. Connection refusal
/// (service not running yet) surfaces as an `io::Error`.
pub async fn exchange(socket: &Path, request: &Frame) -> io::Result<Frame> {
    let mut stream = tokio::time::timeout(IO_TIMEOUT, tokio::net::UnixStream::connect(socket))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pre-login socket connect timed out"))??;
    write_frame(&mut stream, request).await?;
    read_frame(&mut stream).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    fn sample_files() -> Vec<(SnapshotFile, Vec<u8>)> {
        vec![
            (SnapshotFile::DeviceKey, vec![7; 32]),
            (SnapshotFile::GroupState, b"{}".to_vec()),
        ]
    }

    #[tokio::test]
    async fn framed_exchange_roundtrips_and_rejects_truncated_or_oversized_frames() {
        for frame in [
            Frame::Status,
            Frame::Release,
            Frame::Snapshot { files: sample_files() },
            Frame::State {
                enabled: true,
                owner: OwnerView::Other,
                snapshot: true,
            },
            Frame::Failed { error: "denied".into() },
        ] {
            let (mut a, mut b) = duplex(65536);
            write_frame(&mut a, &frame).await.unwrap();
            assert_eq!(read_frame(&mut b).await.unwrap(), frame);
        }

        let encoded = Frame::Status.encode().unwrap();
        for end in 0..encoded.len() {
            assert!(Frame::decode(&encoded[..end]).is_err());
        }
        assert!(Frame::decode(b"OPL1\xff").is_err());

        let (mut a, mut b) = duplex(64);
        a.write_u32_le((MAX_FRAME + 1) as u32).await.unwrap();
        assert_eq!(read_frame(&mut b).await.unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn snapshot_frames_reject_unknown_duplicate_missing_or_lying_lengths() {
        let frame = |files: &[(u8, Vec<u8>)]| {
            let mut out = b"OPL1\x02".to_vec();
            out.push(files.len() as u8);
            for (id, bytes) in files {
                out.push(*id);
                out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                out.extend_from_slice(bytes);
            }
            out
        };
        let key = (SnapshotFile::DeviceKey as u8, vec![1; 32]);
        let group = (SnapshotFile::GroupState as u8, b"{}".to_vec());
        assert!(Frame::decode(&frame(&[key.clone(), group.clone()])).is_ok());
        assert!(Frame::decode(&frame(&[key.clone(), group.clone(), (99, vec![])])).is_err());
        assert!(Frame::decode(&frame(&[key.clone(), group.clone(), group.clone()])).is_err());
        assert!(Frame::decode(&frame(std::slice::from_ref(&key))).is_err());
        assert!(Frame::decode(&frame(&[(SnapshotFile::DeviceKey as u8, vec![1; 31]), group.clone()])).is_err());
        let mut lying = frame(&[key, group]);
        lying[7..11].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Frame::decode(&lying).is_err());
    }
}
