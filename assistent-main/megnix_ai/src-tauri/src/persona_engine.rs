use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

/// V3.2 Strict Canonical Representation of a Persona Card
/// Replaces arbitrary structs with a mathematically deterministic snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaIR {
    pub schema_version: String,
    pub persona_version: String,
    pub snapshot_id: String,
    pub checksum: String,
    // The canonical representation stores all fields in a sorted BTreeMap constraint
    // with strict nullability.
    pub record: BTreeMap<String, Option<serde_json::Value>>,
}

impl PersonaIR {
    /// Applies strict Canonicalization rules:
    /// - UTF-8 NFC Normalization on all string values
    /// - Sorted keys (enforced by BTreeMap)
    /// - Explicit nulls
    pub fn canonicalize_value(val: &serde_json::Value) -> serde_json::Value {
        match val {
            serde_json::Value::String(s) => {
                // UTF-8 NFC
                let nfc: String = s.nfc().collect();
                serde_json::Value::String(nfc)
            }
            serde_json::Value::Object(obj) => {
                // Recursively sort keys (serde_json::Map preserves insertion order, so we rebuild into a sorted map)
                let mut map = serde_json::Map::new();
                let mut keys: Vec<&String> = obj.keys().collect();
                keys.sort();
                for k in keys {
                    map.insert(k.clone(), Self::canonicalize_value(obj.get(k).unwrap()));
                }
                serde_json::Value::Object(map)
            }
            serde_json::Value::Array(arr) => {
                // Deterministic array ordering if semantic-free? For now just recursive normalize.
                let normalized: Vec<serde_json::Value> =
                    arr.iter().map(Self::canonicalize_value).collect();
                serde_json::Value::Array(normalized)
            }
            serde_json::Value::Number(n) => {
                // Floats -> fixed precision (6 decimals)
                if let Some(f) = n.as_f64() {
                    let fixed = (f * 1_000_000.0).round() / 1_000_000.0;
                    if let Some(num) = serde_json::Number::from_f64(fixed) {
                        return serde_json::Value::Number(num);
                    }
                }
                val.clone()
            }
            _ => val.clone(), // null, boolean
        }
    }

    /// Recursively canonicalizes a full record
    pub fn build_canonical_record(
        raw_record: serde_json::Value,
    ) -> BTreeMap<String, Option<serde_json::Value>> {
        let mut map = BTreeMap::new();
        if let serde_json::Value::Object(obj) = Self::canonicalize_value(&raw_record) {
            for (k, v) in obj {
                map.insert(k, if v.is_null() { None } else { Some(v) });
            }
        }
        map
    }

    /// Generates absolute deterministic SHA256 checksum
    pub fn generate_checksum(record: &BTreeMap<String, Option<serde_json::Value>>) -> String {
        let json_str = serde_json::to_string(record).unwrap();
        let mut hasher = Sha256::new();
        hasher.update(json_str.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// Validates the hash contract completely
    pub fn validate_contract(&self) -> Result<()> {
        let expected_checksum = Self::generate_checksum(&self.record);
        if self.checksum != expected_checksum {
            return Err(anyhow!("Hash Contract Violation: checksum drift detected."));
        }

        // Semver checks (basic parsing validation)
        if self.schema_version.is_empty() {
            return Err(anyhow!("Schema Version missing"));
        }

        // Schema pinning
        if self.schema_version != "3.2" {
            // Note: In real setup, trigger transform(old->new) here
            return Err(anyhow!(
                "Schema version mismatch. Expected 3.2, got {}",
                self.schema_version
            ));
        }

        Ok(())
    }

    /// Migration Layer: On schema change transform(old -> new)
    pub fn migrate_from_old(raw_json: &str) -> Result<Arc<Self>> {
        let mut raw_val: serde_json::Value = serde_json::from_str(raw_json)?;

        // 1. Check version
        let version = raw_val
            .get("schema_version")
            .and_then(|v| v.as_str())
            .unwrap_or("legacy");

        // 2. Transform Phase
        if version != "3.2" {
            // Example Transform: legacy -> 3.2
            if let Some(obj) = raw_val.as_object_mut() {
                // Ensure explicit tags field instead of implicit missing
                if !obj.contains_key("tags") {
                    obj.insert("tags".to_string(), serde_json::json!([]));
                }
                // Ensure nulls instead of missing
                if !obj.contains_key("category_id") {
                    obj.insert("category_id".to_string(), serde_json::Value::Null);
                }

                obj.insert("schema_version".to_string(), serde_json::json!("3.2"));
            }
        }

        // 3. Canonicalize & Re-Hash
        let canonical_record = Self::build_canonical_record(raw_val);
        let valid_checksum = Self::generate_checksum(&canonical_record);

        let ir = PersonaIR {
            schema_version: "3.2".to_string(),
            persona_version: "1.0".to_string(),
            snapshot_id: uuid::Uuid::new_v4().to_string(),
            checksum: valid_checksum,
            record: canonical_record,
        };

        ir.validate_contract()?; // Safety validation before activation

        Ok(Arc::new(ir))
    }
}
