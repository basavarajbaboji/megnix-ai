use crate::media::MediaFrame;
use anyhow::{anyhow, Result};
use std::net::{SocketAddr, UdpSocket};

pub struct UdpStreamSender {
    socket: UdpSocket,
}

impl UdpStreamSender {
    /// Bind a UDP socket for sending frames.
    pub fn bind(local_addr: &str) -> Result<Self> {
        let socket = UdpSocket::bind(local_addr)?;
        Ok(Self { socket })
    }

    /// Send a serialized MediaFrame to the destination address.
    pub fn send_frame(&self, frame: &MediaFrame, dest: SocketAddr) -> Result<()> {
        let payload = serde_json::to_vec(frame)?;
        if payload.len() > 65507 {
            return Err(anyhow!("Payload size exceeds maximum UDP packet limit"));
        }
        self.socket.send_to(&payload, dest)?;
        Ok(())
    }
}

pub struct UdpStreamReceiver {
    socket: UdpSocket,
}

impl UdpStreamReceiver {
    /// Bind a UDP socket for receiving frames.
    pub fn bind(local_addr: &str) -> Result<Self> {
        let socket = UdpSocket::bind(local_addr)?;
        Ok(Self { socket })
    }

    /// Receive a MediaFrame from the socket.
    pub fn recv_frame(&self) -> Result<(MediaFrame, SocketAddr)> {
        let mut buf = vec![0u8; 65536];
        let (len, src_addr) = self.socket.recv_from(&mut buf)?;
        let frame: MediaFrame = serde_json::from_slice(&buf[..len])?;
        Ok((frame, src_addr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use megnix_protocol::events::MediaSource;

    #[test]
    fn test_udp_stream_transmission() -> Result<()> {
        let sender = UdpStreamSender::bind("127.0.0.1:0")?;// local random port
        let receiver = UdpStreamReceiver::bind("127.0.0.1:0")?;
        
        let dest_addr = receiver.socket.local_addr()?;
        
        let frame = MediaFrame {
            sequence: 42,
            timestamp: 12345678,
            source: MediaSource::Desktop,
            width: 1920,
            height: 1080,
            is_keyframe: true,
            data: vec![9, 9, 9, 9],
        };

        sender.send_frame(&frame, dest_addr)?;

        let (received_frame, src_addr) = receiver.recv_frame()?;
        
        assert_eq!(received_frame.sequence, 42);
        assert_eq!(received_frame.source, MediaSource::Desktop);
        assert_eq!(received_frame.data, vec![9, 9, 9, 9]);
        assert_eq!(src_addr, sender.socket.local_addr()?);

        Ok(())
    }
}
