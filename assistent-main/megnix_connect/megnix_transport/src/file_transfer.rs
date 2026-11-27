use anyhow::{anyhow, Result};
use megnix_protocol::events::FileTransferEvent;
use std::collections::HashMap;

pub struct FileTransferSender {
    transfer_id: String,
    file_name: String,
    data: Vec<u8>,
    chunk_size: usize,
}

impl FileTransferSender {
    pub fn new(transfer_id: String, file_name: String, data: Vec<u8>, chunk_size: usize) -> Self {
        Self {
            transfer_id,
            file_name,
            data,
            chunk_size,
        }
    }

    pub fn get_begin_event(&self, mime_type: String) -> FileTransferEvent {
        FileTransferEvent::FileTransferBegin {
            transfer_id: self.transfer_id.clone(),
            file_name: self.file_name.clone(),
            file_size: self.data.len() as u64,
            mime_type,
        }
    }

    pub fn get_chunk(&self, chunk_index: u64) -> Option<FileTransferEvent> {
        let start = chunk_index as usize * self.chunk_size;
        if start >= self.data.len() {
            return None;
        }
        let end = (start + self.chunk_size).min(self.data.len());
        Some(FileTransferEvent::FileTransferChunk {
            transfer_id: self.transfer_id.clone(),
            chunk_index,
            data: self.data[start..end].to_vec(),
        })
    }

    pub fn get_complete_event(&self) -> FileTransferEvent {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&self.data);
        let checksum = format!("{:x}", hasher.finalize());
        FileTransferEvent::FileTransferComplete {
            transfer_id: self.transfer_id.clone(),
            checksum,
        }
    }
}

pub struct FileTransferReceiver {
    transfer_id: String,
    file_name: String,
    expected_size: u64,
    received_chunks: HashMap<u64, Vec<u8>>,
    pub last_checkpoint: u64,
}

impl FileTransferReceiver {
    pub fn new(transfer_id: String, file_name: String, expected_size: u64) -> Self {
        Self {
            transfer_id,
            file_name,
            expected_size,
            received_chunks: HashMap::new(),
            last_checkpoint: 0,
        }
    }

    pub fn handle_chunk(&mut self, chunk_index: u64, chunk_data: Vec<u8>) -> Option<FileTransferEvent> {
        self.received_chunks.insert(chunk_index, chunk_data);
        
        // Return a checkpoint every 5 chunks
        if chunk_index > 0 && chunk_index % 5 == 0 {
            self.last_checkpoint = chunk_index;
            Some(FileTransferEvent::TransferCheckpoint {
                transfer_id: self.transfer_id.clone(),
                checkpoint_index: chunk_index,
            })
        } else {
            None
        }
    }

    pub fn verify_and_assemble(&self, expected_checksum: &str) -> Result<Vec<u8>> {
        let mut assembled = Vec::new();
        let mut i = 0;
        loop {
            if let Some(chunk) = self.received_chunks.get(&i) {
                assembled.extend_from_slice(chunk);
                i += 1;
            } else {
                break;
            }
        }

        if assembled.len() as u64 != self.expected_size {
            return Err(anyhow!("Assembled size does not match expected size"));
        }

        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&assembled);
        let checksum = format!("{:x}", hasher.finalize());

        if checksum != expected_checksum {
            return Err(anyhow!("Checksum verification failed"));
        }

        Ok(assembled)
    }

    pub fn get_resume_request(&self) -> FileTransferEvent {
        // Resume from the next chunk index that we haven't received
        let mut next_expected = 0;
        while self.received_chunks.contains_key(&next_expected) {
            next_expected += 1;
        }
        FileTransferEvent::ResumeTransferRequest {
            transfer_id: self.transfer_id.clone(),
            last_received_chunk: if next_expected > 0 { next_expected - 1 } else { 0 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_transfer_resumption_and_integrity() -> Result<()> {
        let original_data = vec![1u8; 100];
        let sender = FileTransferSender::new(
            "tx-99".to_string(),
            "test_file.bin".to_string(),
            original_data.clone(),
            16, // 16 bytes per chunk
        );

        // Sender calculates completion event (with SHA-256)
        let complete_evt = sender.get_complete_event();
        let expected_checksum = match complete_evt {
            FileTransferEvent::FileTransferComplete { checksum, .. } => checksum,
            _ => panic!("Expected Complete event"),
        };

        // Receiver starts receiving
        let mut receiver = FileTransferReceiver::new(
            "tx-99".to_string(),
            "test_file.bin".to_string(),
            100,
        );

        // Receive chunks 0, 1, 2
        for i in 0..3 {
            let chunk_evt = sender.get_chunk(i).unwrap();
            if let FileTransferEvent::FileTransferChunk { chunk_index, data, .. } = chunk_evt {
                receiver.handle_chunk(chunk_index, data);
            }
        }

        // Simulate interruption. Receiver generates a resumption request
        let resume_req = receiver.get_resume_request();
        let last_received = match resume_req {
            FileTransferEvent::ResumeTransferRequest { last_received_chunk, .. } => last_received_chunk,
            _ => panic!("Expected ResumeTransferRequest"),
        };
        assert_eq!(last_received, 2); // 0, 1, 2 received, so last_received is 2

        // Resume: Send remaining chunks starting from last_received + 1 (i.e. 3)
        let mut idx = last_received + 1;
        while let Some(chunk_evt) = sender.get_chunk(idx) {
            if let FileTransferEvent::FileTransferChunk { chunk_index, data, .. } = chunk_evt {
                receiver.handle_chunk(chunk_index, data);
            }
            idx += 1;
        }

        // Verify and assemble
        let assembled = receiver.verify_and_assemble(&expected_checksum)?;
        assert_eq!(assembled, original_data);

        Ok(())
    }
}
