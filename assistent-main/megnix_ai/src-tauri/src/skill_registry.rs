use crate::app_paths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub file: String,
}

#[derive(Debug, Clone)]
struct SkillEntry {
    name: String,
    description: String,
    path: PathBuf,
    source: SkillSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkillSource {
    Bundled,
    User,
}

static REGISTRY: OnceLock<Mutex<SkillRegistry>> = OnceLock::new();
static BUNDLED_SKILL_DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();

pub struct SkillRegistry {
    skills: HashMap<String, SkillEntry>,
}

impl SkillRegistry {
    pub fn global() -> &'static Mutex<SkillRegistry> {
        REGISTRY.get_or_init(|| Mutex::new(Self::scan()))
    }

    pub fn init(app: &AppHandle) {
        app_paths::configure(app);
        let _ = BUNDLED_SKILL_DIRS.set(app_paths::bundled_skills_dirs(Some(app)));
        let _ = Self::ensure_user_skills_dir();
        let _ = Self::global();
    }

    pub fn rescan() {
        let mut registry = Self::global().lock().unwrap();
        *registry = Self::scan();
    }

    fn ensure_user_skills_dir() -> Result<PathBuf, String> {
        let dir = app_paths::user_skills_dir();
        std::fs::create_dir_all(&dir).map_err(|err| {
            format!(
                "Failed to create skills directory '{}': {}",
                dir.display(),
                err
            )
        })?;
        Ok(dir)
    }

    fn bundled_dirs() -> Vec<PathBuf> {
        BUNDLED_SKILL_DIRS
            .get()
            .cloned()
            .unwrap_or_else(|| app_paths::bundled_skills_dirs(None))
    }

    fn scan() -> Self {
        let mut skills = HashMap::new();

        for dir in Self::bundled_dirs() {
            Self::scan_dir(&dir, SkillSource::Bundled, &mut skills);
        }

        Self::scan_dir(
            &app_paths::user_skills_dir(),
            SkillSource::User,
            &mut skills,
        );

        println!("[SkillRegistry] Loaded {} skill(s)", skills.len());
        Self { skills }
    }

    fn scan_dir(dir: &Path, source: SkillSource, skills: &mut HashMap<String, SkillEntry>) {
        if !dir.is_dir() {
            return;
        }

        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(err) => {
                eprintln!(
                    "[SkillRegistry] Failed to read skills dir '{}': {}",
                    dir.display(),
                    err
                );
                return;
            }
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }

            let file_stem = match path.file_stem().and_then(|s| s.to_str()) {
                Some(stem) => stem.to_string(),
                None => continue,
            };

            if !is_valid_skill_name(&file_stem) {
                eprintln!(
                    "[SkillRegistry] Skipping invalid skill filename: {}",
                    file_stem
                );
                continue;
            }

            let content = std::fs::read_to_string(&path).unwrap_or_default();
            let description = extract_description(&content, &file_stem);

            skills.insert(
                file_stem.to_ascii_lowercase(),
                SkillEntry {
                    name: file_stem,
                    description,
                    path,
                    source,
                },
            );
        }
    }

    fn to_summary(entry: &SkillEntry) -> SkillSummary {
        SkillSummary {
            name: entry.name.clone(),
            description: entry.description.clone(),
            file: format!("{}.md", entry.name),
        }
    }

    /// User-managed skills only (Settings UI).
    pub fn list_user_skills() -> Vec<SkillSummary> {
        Self::rescan();
        let registry = Self::global().lock().unwrap();
        let mut skills: Vec<SkillSummary> = registry
            .skills
            .values()
            .filter(|entry| entry.source == SkillSource::User)
            .map(Self::to_summary)
            .collect();
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        skills
    }

    /// All skills available to the AI (bundled + user; user overrides bundled names).
    pub fn list() -> Vec<SkillSummary> {
        Self::rescan();
        let registry = Self::global().lock().unwrap();
        let mut skills: Vec<SkillSummary> =
            registry.skills.values().map(Self::to_summary).collect();
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        skills
    }

    pub fn load(name: &str) -> Result<SkillLoadResult, String> {
        if !is_valid_skill_name(name) {
            return Err(format!("Invalid skill name '{}'", name));
        }

        Self::rescan();

        let registry = Self::global().lock().unwrap();
        let key = name.to_ascii_lowercase();
        let entry = registry.skills.get(&key).ok_or_else(|| {
            format!(
                "Skill '{}' not found. Available: {}",
                name,
                Self::available_names(&registry)
            )
        })?;

        let content = std::fs::read_to_string(&entry.path)
            .map_err(|err| format!("Failed to read skill '{}': {}", entry.name, err))?;

        Ok(SkillLoadResult {
            name: entry.name.clone(),
            description: entry.description.clone(),
            content,
        })
    }

    pub fn get_user_skill_content(name: &str) -> Result<String, String> {
        let entry = Self::user_entry(name)?;
        std::fs::read_to_string(&entry.path)
            .map_err(|err| format!("Failed to read skill '{}': {}", entry.name, err))
    }

    pub fn save_user_skill(name: &str, content: &str) -> Result<SkillSummary, String> {
        let entry = Self::user_entry(name)?;
        if !app_paths::is_path_within(&entry.path, &app_paths::user_skills_dir()) {
            return Err("Skill path is outside the user skills directory".to_string());
        }

        std::fs::write(&entry.path, content)
            .map_err(|err| format!("Failed to save skill '{}': {}", entry.name, err))?;

        Self::rescan();
        Self::list_user_skills()
            .into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| "Skill saved but could not be reloaded".to_string())
    }

    pub fn import_from_path(source_path: &str) -> Result<SkillSummary, String> {
        let source = PathBuf::from(source_path);
        if !source.is_file() {
            return Err(format!("File not found: {}", source_path));
        }

        if source.extension().and_then(|e| e.to_str()) != Some("md") {
            return Err("Only .md skill files are supported".to_string());
        }

        let file_stem = source
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "Invalid skill filename".to_string())?
            .to_string();

        if !is_valid_skill_name(&file_stem) {
            return Err(format!(
                "Invalid skill name '{}'. Use letters, numbers, underscores, or hyphens.",
                file_stem
            ));
        }

        Self::validate_import_name(&file_stem)?;

        let user_dir = Self::ensure_user_skills_dir()?;
        let dest = user_dir.join(format!("{}.md", file_stem));

        if let (Ok(src), Ok(dst)) = (source.canonicalize(), dest.canonicalize()) {
            if src == dst {
                return Err(format!(
                    "Skill '{}' is already in your app skills folder. Use Edit instead of importing again.",
                    file_stem
                ));
            }
        }

        // Import = copy into app skills folder only. The original file is never moved or deleted.
        std::fs::copy(&source, &dest).map_err(|err| {
            format!(
                "Failed to copy skill into app folder '{}': {}",
                dest.display(),
                err
            )
        })?;

        Self::rescan();
        Self::list_user_skills()
            .into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(&file_stem))
            .ok_or_else(|| "Skill imported but could not be loaded".to_string())
    }

    pub fn remove(name: &str) -> Result<(), String> {
        if !is_valid_skill_name(name) {
            return Err(format!("Invalid skill name '{}'", name));
        }

        let entry = Self::user_entry(name)?;

        // Remove = delete copy from app skills folder only. Any original source file is untouched.
        std::fs::remove_file(&entry.path)
            .map_err(|err| format!("Failed to remove skill '{}' from app folder: {}", name, err))?;
        Self::rescan();
        Ok(())
    }

    fn validate_import_name(file_stem: &str) -> Result<(), String> {
        let key = file_stem.to_ascii_lowercase();

        let mut bundled = HashMap::new();
        for dir in Self::bundled_dirs() {
            Self::scan_dir(&dir, SkillSource::Bundled, &mut bundled);
        }
        if bundled.contains_key(&key) {
            return Err(format!(
                "Cannot import: built-in skill '{}' already exists. Choose a different filename (e.g. {}_custom or my_{}).",
                file_stem, file_stem, file_stem
            ));
        }

        let mut user_skills = HashMap::new();
        Self::scan_dir(
            &app_paths::user_skills_dir(),
            SkillSource::User,
            &mut user_skills,
        );
        if user_skills.contains_key(&key) {
            return Err(format!(
                "A custom skill named '{}' already exists in your app folder. Edit the existing skill instead of importing again, or rename the file before importing.",
                file_stem
            ));
        }

        Ok(())
    }

    pub fn catalog_for_context() -> String {
        let skills = Self::list();
        if skills.is_empty() {
            return "Available skills: (none — add skills in Settings > Skills Loader)".to_string();
        }

        let lines: Vec<String> = skills
            .iter()
            .map(|s| format!("- {}: {}", s.name, s.description))
            .collect();

        format!(
            "Available skills (load with load_skill_document):\n{}\n\
             Before specialized work, load the matching skill first.",
            lines.join("\n")
        )
    }

    fn user_entry(name: &str) -> Result<SkillEntry, String> {
        if !is_valid_skill_name(name) {
            return Err(format!("Invalid skill name '{}'", name));
        }

        Self::rescan();
        let registry = Self::global().lock().unwrap();
        let key = name.to_ascii_lowercase();
        let entry = registry
            .skills
            .get(&key)
            .ok_or_else(|| format!("Skill '{}' not found", name))?;

        if entry.source != SkillSource::User {
            return Err(format!(
                "Built-in skill '{}' is read-only. Duplicate it as a user skill to customize.",
                entry.name
            ));
        }

        Ok(entry.clone())
    }

    fn available_names(registry: &SkillRegistry) -> String {
        let mut names: Vec<&str> = registry.skills.values().map(|s| s.name.as_str()).collect();
        names.sort_unstable();
        if names.is_empty() {
            "(none)".to_string()
        } else {
            names.join(", ")
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillLoadResult {
    pub name: String,
    pub description: String,
    pub content: String,
}

fn is_valid_skill_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn extract_description(content: &str, fallback_name: &str) -> String {
    if let Some(frontmatter) = parse_frontmatter(content) {
        if let Some(description) = frontmatter.get("description") {
            let trimmed = description.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Some(name) = frontmatter.get("name") {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                return format!("Skill: {}", trimmed);
            }
        }
    }

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("# ") {
            let heading = heading.trim();
            if !heading.is_empty() {
                return heading.to_string();
            }
        }
    }

    format!("Skill: {}", fallback_name.replace('_', " "))
}

fn parse_frontmatter(content: &str) -> Option<HashMap<String, String>> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with("---") {
        return None;
    }

    let rest = trimmed.trim_start_matches("---").trim_start();
    let end = rest.find("\n---")?;
    let block = &rest[..end];

    let mut map = HashMap::new();
    for line in block.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }

    Some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_skill_names() {
        assert!(is_valid_skill_name("pdf"));
        assert!(is_valid_skill_name("business_plan"));
        assert!(!is_valid_skill_name("../escape"));
    }
}
