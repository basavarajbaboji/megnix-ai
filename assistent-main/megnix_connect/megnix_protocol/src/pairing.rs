//! Versioned pairing bootstrap packages.

use serde::{Deserialize, Serialize};

pub const CURRENT_PAIRING_PACKAGE_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairingPackage {
    pub version: u32,
    pub desktop_id: String,
    #[serde(alias = "token")]
    pub pairing_token: String,
    #[serde(default)]
    pub relay_url: Option<String>,
    #[serde(default)]
    pub public_key: String,
    #[serde(default)]
    pub ips: Vec<String>,
    #[serde(default = "default_pairing_port")]
    pub port: u16,
}

fn default_pairing_port() -> u16 {
    9889
}

impl PairingPackage {
    pub fn new(
        desktop_id: String,
        pairing_token: String,
        relay_url: Option<String>,
        public_key: String,
        ips: Vec<String>,
        port: u16,
    ) -> Self {
        Self {
            version: CURRENT_PAIRING_PACKAGE_VERSION,
            desktop_id,
            pairing_token,
            relay_url,
            public_key,
            ips,
            port,
        }
    }

    pub fn is_supported(&self) -> bool {
        self.version > 0 && self.version <= CURRENT_PAIRING_PACKAGE_VERSION
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_token_name() {
        let package: PairingPackage = serde_json::from_str(
            r#"{"version":1,"desktop_id":"desktop","token":"abc","ips":["127.0.0.1"],"port":9889}"#,
        )
        .unwrap();
        assert_eq!(package.pairing_token, "abc");
        assert!(package.is_supported());
    }
}
