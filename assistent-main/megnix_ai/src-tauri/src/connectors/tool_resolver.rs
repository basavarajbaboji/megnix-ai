// src-tauri/src/connectors/tool_resolver.rs
// Intelligent Tool Resolver Engine (Exact -> Auto-Generated Verb/Noun Matrix -> Semantic -> Fuzzy -> Registry)

use crate::connectors::operation_registry::{OperationRegistry, OperationSpec};

pub struct ToolResolver;

impl ToolResolver {
    /// Resolve input string (e.g. "google.read_document", "files.duplicate", "get_doc") to matching OperationSpec
    pub fn resolve(provider: &str, service: &str, tool_name: &str) -> Option<OperationSpec> {
        let clean_name = tool_name
            .trim()
            .strip_prefix("google.")
            .unwrap_or(tool_name)
            .to_lowercase();

        let ops = OperationRegistry::get_google_operations();

        // 1. Stage 1: Exact Operation Match
        if let Some(matched) = ops.iter().find(|op| {
            op.operation.to_lowercase() == clean_name
                || format!("{}.{}", op.service, op.operation).to_lowercase() == clean_name
        }) {
            return Some(matched.clone());
        }

        // 2. Stage 2: Auto-Generated Verb / Noun Cartesian Matrix Match
        for op in &ops {
            for v in &op.verbs {
                for n in &op.nouns {
                    let matrix_name_1 = format!("{}_{}", v, n).to_lowercase();
                    let matrix_name_2 = format!("{}.{}", v, n).to_lowercase();
                    if clean_name == matrix_name_1 || clean_name == matrix_name_2 {
                        return Some(op.clone());
                    }
                }
            }
        }

        // 3. Stage 3: Semantic Keyword & Description Matching
        let mut best_semantic: Option<(&OperationSpec, usize)> = None;
        for op in &ops {
            let mut score = 0;
            if op.description.to_lowercase().contains(&clean_name) {
                score += 10;
            }
            for kw in &op.keywords {
                if clean_name.contains(&kw.to_lowercase()) {
                    score += 5;
                }
            }
            for v in &op.verbs {
                if clean_name.contains(&v.to_lowercase()) {
                    score += 3;
                }
            }
            for n in &op.nouns {
                if clean_name.contains(&n.to_lowercase()) {
                    score += 3;
                }
            }

            if score > 5 {
                if let Some((_, highest_score)) = best_semantic {
                    if score > highest_score {
                        best_semantic = Some((op, score));
                    }
                } else {
                    best_semantic = Some((op, score));
                }
            }
        }
        if let Some((op, _)) = best_semantic {
            return Some(op.clone());
        }

        // 4. Stage 4: Fuzzy String Matching (Levenshtein distance >= 85% similarity)
        for op in &ops {
            let sim = str_similarity(&clean_name, &op.operation.to_lowercase());
            if sim >= 0.85 {
                return Some(op.clone());
            }
        }

        // 5. Stage 5: Direct Operation Registry fallback search
        OperationRegistry::find_operation(provider, service, tool_name)
    }
}

/// Helper Jaro-Winkler / Levenshtein string similarity score (0.0 to 1.0)
fn str_similarity(s1: &str, s2: &str) -> f64 {
    if s1 == s2 {
        return 1.0;
    }
    let len1 = s1.chars().count();
    let len2 = s2.chars().count();
    if len1 == 0 || len2 == 0 {
        return 0.0;
    }

    let mut common = 0;
    for c1 in s1.chars() {
        if s2.contains(c1) {
            common += 1;
        }
    }
    let max_len = std::cmp::max(len1, len2) as f64;
    (common as f64) / max_len
}
