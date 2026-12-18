// src-tauri/src/capability_preflight.rs
// Zero-Latency Capability Preflight Engine for Megnix AI
//
// Purpose:
// Discovers relevant connected application capabilities before LLM generation
// and injects their atomic Markdown documentation into the active turn context.
// Eliminates the 2-turn `load_app_tools` roundtrip penalty while keeping the
// base system prompt clean and minimal.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};
use tauri::AppHandle;

/// Metadata definition for a registered application capability.
#[derive(Debug, Clone)]
pub struct AppCapability {
    pub provider: &'static str,
    pub app: &'static str,
    pub doc_relative_path: &'static str,
    pub keywords: &'static [&'static str],
    pub verbs: &'static [&'static str],
    pub nouns: &'static [&'static str],
    pub priority: u8,
}

/// Catalog of all connected application capabilities across Google, Microsoft, and Telegram ecosystems.
pub const REGISTERED_APP_CAPABILITIES: &[AppCapability] = &[
    // ── Google Workspace Ecosystem ──────────────────────────────────────────
    AppCapability {
        provider: "google",
        app: "gmail",
        doc_relative_path: "google/gmail.md",
        keywords: &["gmail", "email", "emails", "mail", "mails", "inbox", "sent", "outbox", "unread", "starred", "sender", "recipient", "invoice", "receipt", "newsletter", "thread", "threads", "mailbox", "mailboxes"],
        verbs: &["send", "sent", "reply", "forward", "search", "read", "trash", "archive", "star", "draft", "check", "fetch", "list", "get"],
        nouns: &["email", "emails", "mail", "mails", "message", "messages", "draft", "drafts", "attachment", "attachments", "thread", "threads", "label", "filter", "inbox", "sent", "outbox", "subject"],
        priority: 95,
    },
    AppCapability {
        provider: "google",
        app: "calendar",
        doc_relative_path: "google/calendar.md",
        keywords: &["calendar", "schedule", "meeting", "meetings", "event", "events", "appointment", "appointments", "agenda", "gcal", "rsvp"],
        verbs: &["schedule", "create", "reschedule", "cancel", "list", "invite", "book", "delete", "get", "check"],
        nouns: &["meeting", "meetings", "event", "events", "calendar", "invite", "attendee", "slot", "reminder"],
        priority: 90,
    },
    AppCapability {
        provider: "google",
        app: "drive",
        doc_relative_path: "google/drive.md",
        keywords: &["drive", "gdrive", "upload", "download", "cloud storage", "google drive", "backup", "files", "file", "folders", "folder"],
        verbs: &["upload", "download", "share", "move", "copy", "delete", "search", "find", "list", "get"],
        nouns: &["file", "files", "folder", "folders", "directory", "document", "pdf", "drive", "storage"],
        priority: 85,
    },
    AppCapability {
        provider: "google",
        app: "youtube",
        doc_relative_path: "google/youtube.md",
        keywords: &["youtube", "video", "videos", "channel", "channels", "playlist", "yt", "subscriber", "views", "stream"],
        verbs: &["search", "watch", "comment", "like", "dislike", "subscribe", "create", "add"],
        nouns: &["video", "videos", "channel", "playlist", "comment", "subscribers", "analytics"],
        priority: 80,
    },
    AppCapability {
        provider: "google",
        app: "tasks",
        doc_relative_path: "google/tasks.md",
        keywords: &["task", "tasks", "todo", "todo list", "google tasks", "checklist"],
        verbs: &["create", "add", "complete", "finish", "delete", "list", "update", "get"],
        nouns: &["task", "tasks", "list", "item", "todo", "checklist"],
        priority: 75,
    },
    AppCapability {
        provider: "google",
        app: "sheets",
        doc_relative_path: "google/sheets.md",
        keywords: &["sheet", "sheets", "spreadsheet", "spreadsheets", "google sheets", "cells", "rows", "columns", "csv"],
        verbs: &["read", "write", "update", "append", "create", "calculate", "format", "get"],
        nouns: &["spreadsheet", "spreadsheets", "sheet", "sheets", "tab", "cell", "row", "column", "data"],
        priority: 80,
    },
    AppCapability {
        provider: "google",
        app: "docs",
        doc_relative_path: "google/docs.md",
        keywords: &["doc", "docs", "google docs", "document", "documents", "writeup", "draft"],
        verbs: &["create", "write", "read", "append", "edit", "format", "replace", "get"],
        nouns: &["document", "documents", "doc", "docs", "text", "paragraph", "heading", "content"],
        priority: 80,
    },
    AppCapability {
        provider: "google",
        app: "keep",
        doc_relative_path: "google/keep.md",
        keywords: &["keep", "google keep", "quick note", "pinned note", "memo", "notes"],
        verbs: &["note", "save", "pin", "archive", "list", "create", "get"],
        nouns: &["note", "notes", "memo", "pin", "checklist"],
        priority: 70,
    },
    AppCapability {
        provider: "google",
        app: "contacts",
        doc_relative_path: "google/contacts.md",
        keywords: &["contact", "contacts", "address book", "phone number", "google contacts", "colleague"],
        verbs: &["find", "search", "lookup", "add", "update", "delete", "list", "get"],
        nouns: &["contact", "contacts", "person", "email address", "phone", "profile"],
        priority: 70,
    },
    AppCapability {
        provider: "google",
        app: "slides",
        doc_relative_path: "google/slides.md",
        keywords: &["slides", "google slides", "deck", "presentation", "slide deck"],
        verbs: &["create", "add slide", "present", "duplicate", "update"],
        nouns: &["slide", "deck", "presentation", "shape"],
        priority: 70,
    },

    // ── Microsoft 365 Ecosystem ──────────────────────────────────────────────
    AppCapability {
        provider: "microsoft",
        app: "outlook",
        doc_relative_path: "microsoft/outlook.md",
        keywords: &["outlook", "ms email", "office email", "exchange", "microsoft mail", "emails", "mails", "email", "mail", "sent", "outbox", "inbox", "unread", "mailbox", "mailboxes"],
        verbs: &["send", "sent", "reply", "forward", "search", "read", "trash", "draft", "check", "get", "list"],
        nouns: &["email", "emails", "mail", "mails", "message", "messages", "inbox", "sent", "outbox", "attachment", "thread", "subject"],
        priority: 95,
    },
    AppCapability {
        provider: "microsoft",
        app: "teams",
        doc_relative_path: "microsoft/teams.md",
        keywords: &["teams", "microsoft teams", "msteams", "channel message", "team chat"],
        verbs: &["send", "post", "chat", "message", "notify", "list"],
        nouns: &["channel", "chat", "team", "message", "conversation"],
        priority: 90,
    },
    AppCapability {
        provider: "microsoft",
        app: "onedrive",
        doc_relative_path: "microsoft/onedrive.md",
        keywords: &["onedrive", "ms drive", "sharepoint", "microsoft drive", "cloud files"],
        verbs: &["upload", "download", "search", "share", "sync"],
        nouns: &["file", "folder", "onedrive", "document"],
        priority: 85,
    },
    AppCapability {
        provider: "microsoft",
        app: "onenote",
        doc_relative_path: "microsoft/onenote.md",
        keywords: &["onenote", "ms notes", "notebook", "section", "page"],
        verbs: &["create page", "read", "list notebooks", "write"],
        nouns: &["notebook", "section", "page", "note"],
        priority: 80,
    },
    AppCapability {
        provider: "microsoft",
        app: "word",
        doc_relative_path: "microsoft/word.md",
        keywords: &["word", "docx", "ms word", "word document"],
        verbs: &["create", "generate", "write", "export"],
        nouns: &["docx", "document", "doc", "report"],
        priority: 75,
    },
    AppCapability {
        provider: "microsoft",
        app: "excel",
        doc_relative_path: "microsoft/excel.md",
        keywords: &["excel", "xlsx", "ms excel", "excel sheet", "workbook"],
        verbs: &["create", "calculate", "export", "write"],
        nouns: &["xlsx", "spreadsheet", "workbook", "sheet"],
        priority: 75,
    },
    AppCapability {
        provider: "microsoft",
        app: "powerpoint",
        doc_relative_path: "microsoft/powerpoint.md",
        keywords: &["powerpoint", "pptx", "ms powerpoint", "slideshow", "presentation"],
        verbs: &["create", "make deck", "export"],
        nouns: &["pptx", "presentation", "deck", "slide"],
        priority: 75,
    },

    // ── Telegram Ecosystem ───────────────────────────────────────────────────
    AppCapability {
        provider: "telegram",
        app: "telegram",
        doc_relative_path: "telegram/telegram.md",
        keywords: &["telegram", "tg", "telegram message", "tg channel", "tg group"],
        verbs: &["send", "text", "message", "photo", "file", "forward", "search"],
        nouns: &["chat", "channel", "group", "message", "telegram", "photo", "contact"],
        priority: 95,
    },

    // ── WhatsApp Ecosystem ───────────────────────────────────────────────────
    AppCapability {
        provider: "whatsapp",
        app: "whatsapp",
        doc_relative_path: "whatsapp/whatsapp.md",
        keywords: &[
            "whatsapp", "wa", "whatsapp message", "wa group", "wa chat", "whatsapp chat",
            "whatsapp contact", "wa broadcast", "bulk message", "bulk whatsapp"
        ],
        verbs: &["send", "text", "message", "photo", "file", "media", "document", "invoice", "forward", "search", "read", "check", "verify", "broadcast", "bulk", "archive", "pin"],
        nouns: &["chat", "channel", "group", "message", "whatsapp", "wa", "contact", "photo", "document", "invoice", "media", "broadcast"],
        priority: 95,
    },

    // ── Instagram Ecosystem ──────────────────────────────────────────────────
    AppCapability {
        provider: "instagram",
        app: "instagram",
        doc_relative_path: "instagram/instagram.md",
        keywords: &[
            "instagram", "ig", "insta", "instagram dm", "ig dm", "direct message",
            "instagram post", "instagram profile", "ig message", "instagram followers", "reels"
        ],
        verbs: &["send", "dm", "message", "text", "photo", "comment", "like", "search", "read", "check", "fetch", "broadcast", "bulk"],
        nouns: &["dm", "inbox", "thread", "message", "instagram", "ig", "profile", "bio", "followers", "post", "comment", "story"],
        priority: 95,
    },

    // ── Discord Ecosystem ────────────────────────────────────────────────────
    AppCapability {
        provider: "discord",
        app: "discord",
        doc_relative_path: "discord/discord.md",
        keywords: &[
            "discord", "discord server", "discord channel", "discord message", "guild",
            "server channel", "discord bot", "discord chat", "discord dm"
        ],
        verbs: &["send", "text", "message", "reply", "read", "fetch", "list", "channels", "servers", "guilds"],
        nouns: &["discord", "channel", "server", "guild", "message", "chat", "bot", "role", "user"],
        priority: 95,
    },

    // ── Slack Ecosystem ──────────────────────────────────────────────────────
    AppCapability {
        provider: "slack",
        app: "slack",
        doc_relative_path: "slack/slack.md",
        keywords: &[
            "slack", "slack workspace", "slack channel", "slack message", "slack thread",
            "slack upload", "slack file", "slack chat"
        ],
        verbs: &["send", "post", "message", "reply", "read", "fetch", "list", "channels", "upload", "share"],
        nouns: &["slack", "channel", "workspace", "thread", "message", "chat", "file", "user"],
        priority: 95,
    },

    // ── Default Browser Control (text-only DOM snapshots via extension bridge) ──
    AppCapability {
        provider: "browser",
        app: "browser",
        doc_relative_path: "browser/browser.md",
        keywords: &[
            "browser", "chrome", "edge", "brave", "opera", "vivaldi", "firefox",
            "webpage", "website", "current tab", "active tab", "open tab", "tabs",
            "select text", "highlight text", "browser screenshot", "scroll page", "click button"
        ],
        verbs: &["click", "type", "select", "highlight", "scroll", "snapshot", "reload", "navigate", "switch", "close", "capture", "screenshot"],
        nouns: &["browser", "tab", "tabs", "webpage", "website", "page", "button", "link", "selection"],
        priority: 90,
    },
];

/// Global in-memory cache for pre-loaded Markdown documentation files.
static DOC_CACHE: OnceLock<RwLock<HashMap<String, Arc<str>>>> = OnceLock::new();

fn get_doc_cache() -> &'static RwLock<HashMap<String, Arc<str>>> {
    DOC_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

pub struct CapabilityPreflight;

impl CapabilityPreflight {
    /// Warms the in-memory documentation cache at application startup.
    /// Reads all registered markdown documents from disk once and keeps them in memory.
    pub fn init(app: Option<&AppHandle>) {
        let docs_dirs = crate::app_paths::bundled_docs_dirs(app);
        let mut loaded = 0;

        let cache = get_doc_cache();
        let mut write_guard = cache.write().unwrap_or_else(|poisoned| poisoned.into_inner());

        for cap in REGISTERED_APP_CAPABILITIES {
            if write_guard.contains_key(cap.doc_relative_path) {
                continue;
            }

            let mut found_content = None;
            for dir in &docs_dirs {
                let candidate = dir.join(cap.doc_relative_path);
                if candidate.is_file() {
                    if let Ok(content) = std::fs::read_to_string(&candidate) {
                        found_content = Some(content);
                        break;
                    }
                }
            }

            if let Some(content) = found_content {
                write_guard.insert(cap.doc_relative_path.to_string(), Arc::from(content.into_boxed_str()));
                loaded += 1;
            } else {
                tracing::debug!(
                    "[CapabilityPreflight] Doc not found on disk during warmup: {}",
                    cap.doc_relative_path
                );
            }
        }

        tracing::info!(
            "[CapabilityPreflight] Initialized in-memory capability cache with {} application docs.",
            loaded
        );
    }

    /// Retrieve cached markdown content for a given relative path.
    pub fn get_cached_doc(doc_path: &str) -> Option<Arc<str>> {
        let cache = get_doc_cache();
        let read_guard = cache.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        read_guard.get(doc_path).cloned()
    }

    /// Pre-flight capability detection and dynamic context injection.
    ///
    /// Evaluates the user query against:
    /// - Explicit entity/app mentions
    /// - Keyword, noun, and verb matching
    /// - Active connected providers (skips apps whose providers are disconnected)
    /// - Session stickiness (recently used tools)
    ///
    /// Returns formatted Markdown tool specification blocks to inject directly into Turn 1.
    pub fn detect_and_mount(
        user_message: &str,
        connected_providers: &[String],
        recent_tool_names: &[String],
    ) -> Option<String> {
        let normalized_prompt = user_message.trim().to_lowercase();
        if normalized_prompt.is_empty() {
            return None;
        }

        // Tokenize prompt into alphanumeric words and normalized stems (handling plurals & common suffixes)
        let mut words: HashSet<String> = HashSet::new();
        for w in normalized_prompt.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if !w.is_empty() {
                words.insert(w.to_string());
                if w.len() > 3 {
                    if w.ends_with('s') && !w.ends_with("ss") {
                        words.insert(w[..w.len() - 1].to_string());
                    }
                    if w.ends_with("es") {
                        words.insert(w[..w.len() - 2].to_string());
                    }
                    if w.ends_with("ing") {
                        words.insert(w[..w.len() - 3].to_string());
                    }
                }
            }
        }

        // Convert connected providers to lowercase set for fast matching
        let connected_set: HashSet<String> = connected_providers
            .iter()
            .map(|p| p.trim().to_lowercase())
            .collect();

        // Check recent tools for session stickiness
        let recent_tools_lower: Vec<String> = recent_tool_names
            .iter()
            .map(|t| t.trim().to_lowercase())
            .collect();

        let term_matches = |target: &str| -> bool {
            if words.contains(target) {
                return true;
            }
            if target.len() > 3 {
                if target.ends_with('s') && words.contains(&target[..target.len() - 1]) {
                    return true;
                }
                if words.contains(&format!("{}s", target)) {
                    return true;
                }
            }
            if target.contains(' ') && normalized_prompt.contains(target) {
                return true;
            }
            false
        };

        let mut scored_candidates: Vec<(&'static AppCapability, f32)> = Vec::new();

        for cap in REGISTERED_APP_CAPABILITIES {
            // 1. Connection Gate: Provider must be connected
            // We match if provider name is contained in connected_providers (e.g. "google" in "google-default")
            let is_connected = cap.provider == "browser"
                || connected_set.is_empty() // If no connected list provided, assume dev mode allow
                || connected_set.iter().any(|c| c.contains(cap.provider));

            if !is_connected {
                continue;
            }

            let mut score: f32 = 0.0;

            // 2. Exact App / Service Name Match (+0.60)
            if term_matches(cap.app) || normalized_prompt.contains(&format!(" {} ", cap.app)) {
                score += 0.60;
            }

            // 3. Exact Provider Name Match (+0.25)
            if term_matches(cap.provider) {
                score += 0.25;
            }

            // 4. Keyword & Noun Matches (+0.15 each, max +0.50)
            let mut keyword_hits = 0;
            for kw in cap.keywords {
                if term_matches(kw) {
                    keyword_hits += 1;
                }
            }
            for noun in cap.nouns {
                if term_matches(noun) {
                    keyword_hits += 1;
                }
            }
            score += (keyword_hits as f32 * 0.15).min(0.50);

            // 5. Verb Matches (+0.10 each, max +0.25)
            let mut verb_hits = 0;
            for verb in cap.verbs {
                if term_matches(verb) {
                    verb_hits += 1;
                }
            }
            score += (verb_hits as f32 * 0.10).min(0.25);

            // 6. Active Session Stickiness (+0.45)
            let app_signature = format!("{}.{}", cap.provider, cap.app);
            let has_recent_usage = recent_tools_lower.iter().any(|recent| {
                recent.contains(&app_signature)
                    || recent.contains(cap.provider)
                    || recent.contains(cap.app)
                    || (cap.app == "gmail" && (recent.contains("email") || recent.contains("mail") || recent.contains("messages")))
                    || (cap.app == "outlook" && (recent.contains("email") || recent.contains("mail") || recent.contains("outlook")))
                    || (cap.app == "drive" && (recent.contains("drive") || recent.contains("file")))
            });
            if has_recent_usage {
                score += 0.45;
            }

            // Apply priority weighting
            let weighted_score = score * (cap.priority as f32 / 100.0);

            // Confidence Threshold: Require at least 0.30 total score
            if weighted_score >= 0.30 {
                scored_candidates.push((cap, weighted_score));
            }
        }

        if scored_candidates.is_empty() {
            return None;
        }

        // Sort descending by score
        scored_candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        // Mount top matching application docs under an aggregate token budget (~2,500 tokens / 10,000 chars)
        let max_chars = 12_000;
        let mut accumulated_chars = 0;
        let mut mounted_docs = Vec::new();
        let mut mounted_apps = Vec::new();

        for (cap, score) in scored_candidates.into_iter().take(3) {
            if let Some(doc_content) = Self::get_cached_doc(cap.doc_relative_path) {
                let doc_len = doc_content.len();
                if accumulated_chars + doc_len <= max_chars {
                    accumulated_chars += doc_len;
                    mounted_apps.push(format!("{}/{} (confidence: {:.2})", cap.provider, cap.app, score));
                    mounted_docs.push(format!(
                        "### Application Tool Specification: {}/{}\n\n{}\n",
                        cap.provider, cap.app, doc_content
                    ));
                }
            }
        }

        if mounted_docs.is_empty() {
            return None;
        }

        tracing::info!(
            "[CapabilityPreflight] Mounted active tool context for: {}",
            mounted_apps.join(", ")
        );

        let mut output = String::new();
        output.push_str("\n[PRE-LOADED APPLICATION TOOL CAPABILITIES (Turn 1 Execution Active)]\n");
        output.push_str("The following tool specifications have been dynamically loaded for this request based on detected intent.\n");
        output.push_str("You do NOT need to call `load_app_tools` for these apps. Execute actions directly using the exact schemas below:\n\n");
        for doc in mounted_docs {
            output.push_str(&doc);
            output.push_str("\n---\n\n");
        }

        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_test_cache() {
        let cache = get_doc_cache();
        let mut write_guard = cache.write().unwrap();
        write_guard.insert(
            "google/gmail.md".to_string(),
            Arc::from("# Gmail\n\nsearch_emails, send_email\n"),
        );
        write_guard.insert(
            "google/calendar.md".to_string(),
            Arc::from("# Calendar\n\ncreate_event, list_upcoming_events\n"),
        );
        write_guard.insert(
            "telegram/telegram.md".to_string(),
            Arc::from("# Telegram\n\nsend_message, get_chats\n"),
        );
    }

    #[test]
    fn test_preflight_gmail_match() {
        setup_test_cache();
        let prompt = "Find the latest invoice email from Alice and send a reply";
        let providers = vec!["google".to_string()];
        let recent_tools = vec![];

        let result = CapabilityPreflight::detect_and_mount(prompt, &providers, &recent_tools);
        assert!(result.is_some(), "Expected Gmail capability to be mounted");
        let content = result.unwrap();
        assert!(content.contains("google/gmail"), "Expected google/gmail in mounted content");
    }

    #[test]
    fn test_preflight_calendar_match() {
        setup_test_cache();
        let prompt = "Schedule a meeting with Sarah for tomorrow at 3pm";
        let providers = vec!["google".to_string()];
        let recent_tools = vec![];

        let result = CapabilityPreflight::detect_and_mount(prompt, &providers, &recent_tools);
        assert!(result.is_some(), "Expected Calendar capability to be mounted");
        let content = result.unwrap();
        assert!(content.contains("google/calendar"), "Expected google/calendar in mounted content");
    }

    #[test]
    fn test_preflight_disconnected_provider_ignored() {
        setup_test_cache();
        let prompt = "Send an email to Bob";
        // Telegram connected, but Google is NOT connected
        let providers = vec!["telegram".to_string()];
        let recent_tools = vec![];

        let result = CapabilityPreflight::detect_and_mount(prompt, &providers, &recent_tools);
        if let Some(content) = result {
            assert!(!content.contains("google/gmail"), "Gmail should not be mounted when Google provider is disconnected");
        }
    }

    #[test]
    fn test_preflight_session_stickiness() {
        setup_test_cache();
        // Ambiguous follow-up turn without explicit keywords
        let prompt = "Download the attachment from the first result";
        let providers = vec!["google".to_string()];
        let recent_tools = vec!["google.search_emails".to_string()];

        let result = CapabilityPreflight::detect_and_mount(prompt, &providers, &recent_tools);
        assert!(result.is_some(), "Expected stickiness to mount Gmail capability");
        let content = result.unwrap();
        assert!(content.contains("google/gmail"));
    }

    #[test]
    fn test_preflight_sent_shortcut_continuity() {
        setup_test_cache();
        // Terse shortcut follow-up "sent one" after checking email
        let prompt = "sent one";
        let providers = vec!["google-default".to_string()];
        let recent_tools = vec!["Connector: google-default (search_emails)".to_string()];

        let result = CapabilityPreflight::detect_and_mount(prompt, &providers, &recent_tools);
        assert!(result.is_some(), "Expected 'sent one' shortcut with recent email tool to mount Gmail");
        let content = result.unwrap();
        assert!(content.contains("google/gmail"));
    }
}
