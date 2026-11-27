use anyhow::Result;
use megnix_protocol::events::MediaSource;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::{Receiver, Sender};
use tokio::task::JoinHandle;

/// Frame packet representing captured and compressed media.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MediaFrame {
    pub sequence: u64,
    pub timestamp: u64,
    pub source: MediaSource,
    pub width: u32,
    pub height: u32,
    pub is_keyframe: bool,
    pub data: Vec<u8>,
}

pub struct MediaStreamSender {
    source: MediaSource,
    active: Arc<Mutex<bool>>,
    handle: Option<JoinHandle<()>>,
}

impl MediaStreamSender {
    pub fn new(source: MediaSource) -> Self {
        Self {
            source,
            active: Arc::new(Mutex::new(false)),
            handle: None,
        }
    }

    /// Start a loop capturing mock media frames from the source and broadcasting them to target channel.
    pub fn start(&mut self, target_tx: Sender<MediaFrame>, fps: u32) -> Result<()> {
        let mut active_lock = self.active.lock().unwrap();
        if *active_lock {
            return Ok(());
        }
        *active_lock = true;

        let active = self.active.clone();
        let source = self.source.clone();
        let interval = Duration::from_millis(1000 / fps as u64);

        let handle = tokio::spawn(async move {
            let mut seq = 0;
            loop {
                {
                    let lock = active.lock().unwrap();
                    if !*lock {
                        break;
                    }
                }

                let timestamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;

                // Mock video frame payload (gradients or noise simulation)
                let width = 1280;
                let height = 720;
                let is_keyframe = seq % 30 == 0;
                let mock_frame_data = vec![seq as u8; 100]; // simulated compressed video payload

                let frame = MediaFrame {
                    sequence: seq,
                    timestamp,
                    source: source.clone(),
                    width,
                    height,
                    is_keyframe,
                    data: mock_frame_data,
                };

                if target_tx.send(frame).await.is_err() {
                    break; // Channel closed
                }

                seq += 1;
                tokio::time::sleep(interval).await;
            }
        });

        self.handle = Some(handle);
        Ok(())
    }

    /// Stop the streaming loop.
    pub fn stop(&mut self) {
        let mut active_lock = self.active.lock().unwrap();
        *active_lock = false;
        if let Some(h) = self.handle.take() {
            h.abort();
        }
    }
}

pub struct MediaStreamReceiver {
    frame_rx: Receiver<MediaFrame>,
}

impl MediaStreamReceiver {
    pub fn new(frame_rx: Receiver<MediaFrame>) -> Self {
        Self { frame_rx }
    }

    /// Receive the next media frame.
    pub async fn next_frame(&mut self) -> Option<MediaFrame> {
        self.frame_rx.recv().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    #[tokio::test]
    async fn test_media_stream_sender_receiver() -> Result<()> {
        let (tx, rx) = mpsc::channel(100);
        let mut sender = MediaStreamSender::new(MediaSource::Monitor(1));
        let mut receiver = MediaStreamReceiver::new(rx);

        sender.start(tx, 60)?;

        // Receive at least 3 frames
        for i in 0..3 {
            let frame = receiver.next_frame().await;
            assert!(frame.is_some());
            let f = frame.unwrap();
            assert_eq!(f.sequence, i as u64);
            assert_eq!(f.source, MediaSource::Monitor(1));
            assert_eq!(f.data, vec![i as u8; 100]);
        }

        sender.stop();
        Ok(())
    }
}
