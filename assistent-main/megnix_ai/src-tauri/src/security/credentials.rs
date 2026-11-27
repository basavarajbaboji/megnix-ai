use anyhow::Result;
use keyring::Entry;

const GOOGLE_APP_ID: &str = "desktop-assistant/google";
const GOOGLE_TOKENS_KEY: &str = "google_tokens";

const MICROSOFT_APP_ID: &str = "desktop-assistant/microsoft";
const MICROSOFT_TOKENS_KEY: &str = "microsoft_tokens";

const OPENAI_APP_ID: &str = "desktop-assistant/openai";
const OPENAI_TOKENS_KEY: &str = "openai_tokens";

pub trait SecretStore {
    fn save(&self, app_id: &str, key: &str, value: &str) -> Result<()>;
    fn load(&self, app_id: &str, key: &str) -> Result<Option<String>>;
    fn delete(&self, app_id: &str, key: &str) -> Result<()>;
}

pub struct WindowsSecretStore;

impl SecretStore for WindowsSecretStore {
    fn save(&self, app_id: &str, key: &str, value: &str) -> Result<()> {
        let entry = Entry::new(app_id, key)?;
        entry.set_password(value)?;
        Ok(())
    }

    fn load(&self, app_id: &str, key: &str) -> Result<Option<String>> {
        let entry = Entry::new(app_id, key)?;
        match entry.get_password() {
            Ok(val) => Ok(Some(val)),
            Err(_) => Ok(None),
        }
    }

    fn delete(&self, app_id: &str, key: &str) -> Result<()> {
        let entry = Entry::new(app_id, key)?;
        entry.delete_password()?;
        Ok(())
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct GoogleTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expiry: u64, // Unix timestamp
    pub scopes: Vec<String>,
    pub email: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
}

impl GoogleTokens {
    pub fn should_refresh(&self) -> bool {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Refresh if expiring in less than 5 minutes (300 seconds)
        self.expiry <= now + 300
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct MicrosoftTokens {
    #[serde(skip_serializing, default)]
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expiry: u64, // Unix timestamp
    pub scopes: Vec<String>,
    pub email: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
}

impl MicrosoftTokens {
    pub fn should_refresh(&self) -> bool {
        if self.access_token.is_empty() {
            return true;
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Refresh if expiring in less than 5 minutes (300 seconds)
        self.expiry <= now + 300
    }
}

impl WindowsSecretStore {
    pub fn save_google_tokens(&self, tokens: &GoogleTokens) -> Result<()> {
        self.save(
            GOOGLE_APP_ID,
            GOOGLE_TOKENS_KEY,
            &serde_json::to_string(tokens)?,
        )
    }

    pub fn load_google_tokens(&self) -> Result<Option<GoogleTokens>> {
        match self.load(GOOGLE_APP_ID, GOOGLE_TOKENS_KEY)? {
            Some(raw) => Ok(Some(serde_json::from_str(&raw)?)),
            None => Ok(None),
        }
    }

    pub fn clear_google_tokens(&self) -> Result<()> {
        self.delete(GOOGLE_APP_ID, GOOGLE_TOKENS_KEY)?;
        Ok(())
    }

    pub fn save_microsoft_tokens(&self, tokens: &MicrosoftTokens) -> Result<()> {
        self.save(
            MICROSOFT_APP_ID,
            MICROSOFT_TOKENS_KEY,
            &serde_json::to_string(tokens)?,
        )
    }

    pub fn load_microsoft_tokens(&self) -> Result<Option<MicrosoftTokens>> {
        match self.load(MICROSOFT_APP_ID, MICROSOFT_TOKENS_KEY)? {
            Some(raw) => {
                let tokens: MicrosoftTokens = serde_json::from_str(&raw)?;
                Ok(Some(tokens))
            }
            None => Ok(None),
        }
    }

    pub fn clear_microsoft_tokens(&self) -> Result<()> {
        self.delete(MICROSOFT_APP_ID, MICROSOFT_TOKENS_KEY)?;
        Ok(())
    }

    pub fn save_openai_tokens(&self, tokens: &OpenAiTokens) -> Result<()> {
        self.save(
            OPENAI_APP_ID,
            OPENAI_TOKENS_KEY,
            &serde_json::to_string(tokens)?,
        )
    }

    pub fn load_openai_tokens(&self) -> Result<Option<OpenAiTokens>> {
        match self.load(OPENAI_APP_ID, OPENAI_TOKENS_KEY)? {
            Some(raw) => {
                let tokens: OpenAiTokens = serde_json::from_str(&raw)?;
                Ok(Some(tokens))
            }
            None => Ok(None),
        }
    }

    pub fn clear_openai_tokens(&self) -> Result<()> {
        self.delete(OPENAI_APP_ID, OPENAI_TOKENS_KEY)?;
        Ok(())
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct OpenAiTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expiry: u64, // Unix timestamp
    pub scopes: Vec<String>,
    pub email: Option<String>,
    pub display_name: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
}

impl OpenAiTokens {
    pub fn should_refresh(&self) -> bool {
        if self.access_token.is_empty() {
            return true;
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Refresh if expiring in less than 5 minutes (300 seconds)
        self.expiry <= now + 300
    }
}
