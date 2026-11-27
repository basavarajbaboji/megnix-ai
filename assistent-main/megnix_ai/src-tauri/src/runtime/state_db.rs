// src-tauri/src/runtime/state_db.rs
// StateDB — Extensible Plugin-Based Domain States.

use crate::runtime::event_bus::RuntimeEvent;
use std::collections::HashMap;
use std::path::PathBuf;

/// Event wrapper to match the BusEvent concept from the implementation plan.
#[derive(Debug, Clone)]
pub enum BusEvent {
    GitStatusChanged { branch: String, diff: String },
    FileOpened { path: PathBuf },
    TerminalOutputAppended { pid: u32, line: String },
    BrowserTabCreated { id: String, url: String },
    Legacy(RuntimeEvent),
}

pub trait StateDomain: Send + Sync {
    fn name(&self) -> &str;
    fn handle_event(&mut self, event: &BusEvent);
    fn query(&self, query_json: serde_json::Value) -> serde_json::Value;
}

pub struct StateDB {
    domains: HashMap<String, Box<dyn StateDomain>>,
}

impl StateDB {
    pub fn new() -> Self {
        let mut db = Self {
            domains: HashMap::new(),
        };
        db.register_domain(Box::new(WorkspaceDomain::new()));
        db.register_domain(Box::new(GitDomain::new()));
        db.register_domain(Box::new(TerminalDomain::new()));
        db
    }

    pub fn register_domain(&mut self, domain: Box<dyn StateDomain>) {
        self.domains.insert(domain.name().to_string(), domain);
    }

    pub fn handle_incoming_event(&mut self, event: &BusEvent) {
        for domain in self.domains.values_mut() {
            domain.handle_event(event);
        }
    }

    pub fn query(&self, domain_name: &str, query: serde_json::Value) -> Option<serde_json::Value> {
        self.domains.get(domain_name).map(|d| d.query(query))
    }
}

// ── Workspace Domain Plugin ──────────────────────────────────────────────────

pub struct WorkspaceDomain {
    pub active_file: Option<PathBuf>,
    pub file_cache: HashMap<PathBuf, String>,
}

impl WorkspaceDomain {
    pub fn new() -> Self {
        Self {
            active_file: None,
            file_cache: HashMap::new(),
        }
    }
}

impl StateDomain for WorkspaceDomain {
    fn name(&self) -> &str {
        "workspace"
    }

    fn handle_event(&mut self, event: &BusEvent) {
        if let BusEvent::FileOpened { path } = event {
            self.active_file = Some(path.clone());
        }
    }

    fn query(&self, _query_json: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "active_file": self.active_file.as_ref().map(|p| p.to_string_lossy()),
            "cached_file_count": self.file_cache.len()
        })
    }
}

// ── Git Domain Plugin ────────────────────────────────────────────────────────

pub struct GitDomain {
    pub current_branch: String,
    pub diff_summary: String,
}

impl GitDomain {
    pub fn new() -> Self {
        Self {
            current_branch: "main".to_string(),
            diff_summary: String::new(),
        }
    }
}

impl StateDomain for GitDomain {
    fn name(&self) -> &str {
        "git"
    }

    fn handle_event(&mut self, event: &BusEvent) {
        if let BusEvent::GitStatusChanged { branch, diff } = event {
            self.current_branch = branch.clone();
            self.diff_summary = diff.clone();
        }
    }

    fn query(&self, _query_json: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "branch": self.current_branch,
            "diff_summary": self.diff_summary
        })
    }
}

// ── Terminal Domain Plugin ───────────────────────────────────────────────────

pub struct TerminalDomain {
    pub active_terminals: HashMap<u32, Vec<String>>,
}

impl TerminalDomain {
    pub fn new() -> Self {
        Self {
            active_terminals: HashMap::new(),
        }
    }
}

impl StateDomain for TerminalDomain {
    fn name(&self) -> &str {
        "terminal"
    }

    fn handle_event(&mut self, event: &BusEvent) {
        if let BusEvent::TerminalOutputAppended { pid, line } = event {
            self.active_terminals
                .entry(*pid)
                .or_default()
                .push(line.clone());
        }
    }

    fn query(&self, query_json: serde_json::Value) -> serde_json::Value {
        let pid = query_json
            .get("pid")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        if let Some(p) = pid {
            serde_json::json!({
                "pid": p,
                "lines": self.active_terminals.get(&p)
            })
        } else {
            serde_json::json!({
                "active_pids": self.active_terminals.keys().collect::<Vec<_>>()
            })
        }
    }
}
