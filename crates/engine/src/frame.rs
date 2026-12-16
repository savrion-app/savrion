//! One message on the pipe: its length, then that many bytes of JSON. `apps/desktop` uses this file too.

use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub async fn write(to: &mut (impl AsyncWrite + Unpin), json: &[u8]) -> io::Result<()> {
    to.write_all(&(json.len() as u32).to_le_bytes()).await?;
    to.write_all(json).await?;
    to.flush().await
}

pub async fn read(from: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    from.read_exact(&mut len).await?;
    let len = u32::from_le_bytes(len) as usize;
    if len > protocol::MAX_FRAME {
        return Err(io::Error::other("The message is too long"));
    }
    // Grows with what really arrives, so a wrong length can't take the memory.
    let mut json = Vec::new();
    from.take(len as u64).read_to_end(&mut json).await?;
    if json.len() < len {
        Err(io::ErrorKind::UnexpectedEof.into())
    } else {
        Ok(json)
    }
}
