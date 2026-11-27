// src-tauri/src/runtime/artifact_store.rs
// Immutable Artifact Store — Git-style hash addressing.

use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ArtifactKind {
    Plan,
    TerminalOutput,
    CompilerLogs,
    Diff,
}

pub struct Artifact {
    pub sha256: String,
    pub parent_hash: Option<String>,
    pub producer_id: String,
    pub consumer_ids: Vec<String>,
    pub timestamp_ms: u64,
    pub data: Vec<u8>,
}

pub struct ArtifactStore {
    pub base_dir: PathBuf,
    artifacts: HashMap<String, Artifact>,
}

impl ArtifactStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            artifacts: HashMap::new(),
        }
    }

    pub fn insert(
        &mut self,
        data: &[u8],
        producer: &str,
        kind: ArtifactKind,
        parent_hash: Option<String>,
    ) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(data);
        let hash = format!("{:x}", hasher.finalize());

        let artifact = Artifact {
            sha256: hash.clone(),
            parent_hash,
            producer_id: producer.to_string(),
            consumer_ids: Vec::new(),
            timestamp_ms: chrono::Utc::now().timestamp_millis() as u64,
            data: data.to_vec(),
        };

        self.artifacts.insert(hash.clone(), artifact);
        hash
    }

    pub fn add_consumer(&mut self, hash: &str, consumer_id: &str) -> bool {
        if let Some(artifact) = self.artifacts.get_mut(hash) {
            if !artifact.consumer_ids.contains(&consumer_id.to_string()) {
                artifact.consumer_ids.push(consumer_id.to_string());
            }
            true
        } else {
            false
        }
    }

    pub fn get(&self, hash: &str) -> Option<&Artifact> {
        self.artifacts.get(hash)
    }
}
