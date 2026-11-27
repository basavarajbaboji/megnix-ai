// src-tauri/src/path/resolver.rs
use crate::path::aliases::AliasEngine;
use crate::path::cache::{CacheKey, PathCache, ResolvedPath};
use crate::path::context::PathContext;
use crate::path::errors::{PathError, PathResult};
use crate::path::normalize::normalize_and_clean;
use crate::path::parser::expand_raw_input;
use crate::path::trust::classify_path_trust;
use camino::Utf8PathBuf;
use once_cell::sync::Lazy;
use std::path::PathBuf;

static GLOBAL_ALIAS_ENGINE: Lazy<AliasEngine> = Lazy::new(AliasEngine::default_engine);
static GLOBAL_PATH_CACHE: Lazy<PathCache> = Lazy::new(PathCache::new);

pub struct PathResolver;

impl PathResolver {
    pub fn resolve(input: &str, context: &PathContext) -> PathResult<ResolvedPath> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(PathError::InvalidPath("Empty path input".to_string()));
        }

        // Cache Check
        let cache_key = CacheKey {
            input: trimmed.to_string(),
            workspace_id: context.workspace_id(),
        };

        if let Some(cached) = GLOBAL_PATH_CACHE.get(&cache_key) {
            return Ok(cached);
        }

        // Stage 1: Parser & Expansion (shellexpand)
        let expanded = expand_raw_input(trimmed)?;

        // Stage 2: Alias Engine (Structured Typed Aliases)
        let base_path_buf =
            if let Some(alias_path) = GLOBAL_ALIAS_ENGINE.resolve_alias(&expanded, context) {
                alias_path
            } else {
                PathBuf::from(&expanded)
            };

        // Stage 3 & 4: Normalization & Canonicalization (normpath + dunce)
        let cleaned_buf = normalize_and_clean(&base_path_buf);

        // Convert to Utf8PathBuf (camino)
        let utf8_path = Utf8PathBuf::from_path_buf(cleaned_buf.clone()).map_err(|_| {
            PathError::InvalidPath(format!("Path contains invalid UTF-8: {:?}", cleaned_buf))
        })?;

        // Metadata inspection (disk stats)
        let exists = cleaned_buf.exists();
        let is_directory = cleaned_buf.is_dir();
        let is_symlink = cleaned_buf.is_symlink();
        let canonical_path = cleaned_buf.canonicalize().ok();

        // Stage 5: Multi-Tier Trust Classification
        let trust_level = classify_path_trust(&cleaned_buf, context.project_root());

        let is_workspace_relative = if let Some(root) = context.project_root() {
            cleaned_buf.starts_with(root)
        } else {
            false
        };

        let resolved = ResolvedPath {
            original_input: trimmed.to_string(),
            expanded_input: expanded,
            utf8_path,
            canonical_path,
            trust_level,
            exists,
            is_directory,
            is_symlink,
            is_workspace_relative,
        };

        // Store in cache
        GLOBAL_PATH_CACHE.insert(cache_key, resolved.clone());

        Ok(resolved)
    }

    pub fn invalidate_cache(workspace_id: &str) {
        GLOBAL_PATH_CACHE.invalidate_workspace(workspace_id);
    }
}
