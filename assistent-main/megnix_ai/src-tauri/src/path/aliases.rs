// src-tauri/src/path/aliases.rs
use crate::path::context::PathContext;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AliasTarget {
    UserHome,
    UserDownloads,
    UserDesktop,
    UserDocuments,
    UserPictures,
    UserVideos,
    UserMusic,
    SystemTemp,
    Workspace,
    Absolute { path: String },
}

pub struct AliasEngine {
    aliases: HashMap<String, AliasTarget>,
}

impl AliasEngine {
    pub fn default_engine() -> Self {
        let mut map = HashMap::new();
        map.insert("home".to_string(), AliasTarget::UserHome);
        map.insert("userprofile".to_string(), AliasTarget::UserHome);
        map.insert("downloads".to_string(), AliasTarget::UserDownloads);
        map.insert("download".to_string(), AliasTarget::UserDownloads);
        map.insert("desktop".to_string(), AliasTarget::UserDesktop);
        map.insert("documents".to_string(), AliasTarget::UserDocuments);
        map.insert("document".to_string(), AliasTarget::UserDocuments);
        map.insert("pictures".to_string(), AliasTarget::UserPictures);
        map.insert("photos".to_string(), AliasTarget::UserPictures);
        map.insert("videos".to_string(), AliasTarget::UserVideos);
        map.insert("movies".to_string(), AliasTarget::UserVideos);
        map.insert("music".to_string(), AliasTarget::UserMusic);
        map.insert("audio".to_string(), AliasTarget::UserMusic);
        map.insert("temp".to_string(), AliasTarget::SystemTemp);
        map.insert("tmp".to_string(), AliasTarget::SystemTemp);
        map.insert("workspace".to_string(), AliasTarget::Workspace);

        Self { aliases: map }
    }

    pub fn resolve_alias(&self, input: &str, context: &PathContext) -> Option<PathBuf> {
        let key = input.trim().to_lowercase();
        let target = self.aliases.get(&key)?;

        match target {
            AliasTarget::UserHome => panic_safe_home(),
            AliasTarget::UserDownloads => directories::UserDirs::new()
                .map(|u| {
                    u.download_dir()
                        .unwrap_or_else(|| u.home_dir())
                        .to_path_buf()
                })
                .or_else(panic_safe_home),
            AliasTarget::UserDesktop => directories::UserDirs::new()
                .map(|u| {
                    u.desktop_dir()
                        .unwrap_or_else(|| u.home_dir())
                        .to_path_buf()
                })
                .or_else(panic_safe_home),
            AliasTarget::UserDocuments => directories::UserDirs::new()
                .map(|u| {
                    u.document_dir()
                        .unwrap_or_else(|| u.home_dir())
                        .to_path_buf()
                })
                .or_else(panic_safe_home),
            AliasTarget::UserPictures => directories::UserDirs::new()
                .and_then(|u| u.picture_dir().map(|p| p.to_path_buf()))
                .or_else(panic_safe_home),
            AliasTarget::UserVideos => directories::UserDirs::new()
                .and_then(|u| u.video_dir().map(|v| v.to_path_buf()))
                .or_else(panic_safe_home),
            AliasTarget::UserMusic => directories::UserDirs::new()
                .and_then(|u| u.audio_dir().map(|a| a.to_path_buf()))
                .or_else(panic_safe_home),
            AliasTarget::SystemTemp => Some(std::env::temp_dir()),
            AliasTarget::Workspace => context
                .project_root()
                .map(|p| p.to_path_buf())
                .or_else(panic_safe_home),
            AliasTarget::Absolute { path } => Some(PathBuf::from(path)),
        }
    }
}

pub fn panic_safe_home() -> Option<PathBuf> {
    directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .or_else(|| std::env::current_dir().ok())
        .or_else(|| Some(PathBuf::from(".")))
}
