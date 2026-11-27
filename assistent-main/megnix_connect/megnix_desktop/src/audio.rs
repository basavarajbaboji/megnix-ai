use anyhow::Result;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct AudioCapture {
    active: Arc<Mutex<bool>>,
    handle: Option<tokio::task::JoinHandle<()>>,
}

impl AudioCapture {
    pub fn new() -> Self {
        Self {
            active: Arc::new(Mutex::new(false)),
            handle: None,
        }
    }

    pub fn start(&mut self, callback: impl Fn(Vec<f32>) + Send + Sync + 'static) -> Result<()> {
        let mut active = self.active.lock().unwrap();
        if *active {
            return Ok(());
        }
        *active = true;

        let active_clone = self.active.clone();
        let handle = tokio::spawn(async move {
            loop {
                {
                    let lock = active_clone.lock().unwrap();
                    if !*lock {
                        break;
                    }
                }

                // Simulate captured audio frame (PCM f32 loopback buffer, e.g., 480 samples @ 48kHz for a 10ms segment)
                let simulated_samples = vec![0.0f32; 480];
                callback(simulated_samples);

                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });

        self.handle = Some(handle);
        Ok(())
    }

    pub fn stop(&mut self) {
        let mut active = self.active.lock().unwrap();
        *active = false;
        if let Some(h) = self.handle.take() {
            h.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn test_audio_capture_loopback() -> Result<()> {
        let mut capture = AudioCapture::new();
        let counter = Arc::new(AtomicUsize::new(0));

        let counter_clone = counter.clone();
        capture.start(move |_samples| {
            counter_clone.fetch_add(1, Ordering::SeqCst);
        })?;

        tokio::time::sleep(Duration::from_millis(50)).await;
        capture.stop();

        let count = counter.load(Ordering::SeqCst);
        assert!(count > 0, "Audio capture should have recorded some simulated frames");
        Ok(())
    }
}
