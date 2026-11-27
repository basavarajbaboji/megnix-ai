// src-tauri/src/task_directives.rs
//
// Unified Document Task Directives for Megnix AI
//
// Architecture:
// - Deterministic and cheap: pure Rust evaluation, zero LLM calls.
// - Accurately routes 6 document formats: PDF, DOCX, PPTX, XLSX, XML, CSV.
// - Target-Format Aware: In multi-format requests (e.g. "convert docx to PDF"),
//   the requested target output format takes priority.
// - Implementation-neutral: Directs the AI to produce/modify a real, valid artifact
//   and verify it, while leaving the concrete tool/runtime choice to the model.
// - Strictly ignores read-only, open, search, and informational requests.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocFormat {
    Pdf,
    Docx,
    Pptx,
    Xlsx,
    Xml,
    Csv,
}

pub fn detect_task_directive(user_message: &str) -> Option<String> {
    let text = normalize(user_message);

    if text.is_empty() {
        return None;
    }

    detect_doc_format_intent(&text).map(build_directive)
}

fn detect_doc_format_intent(text: &str) -> Option<DocFormat> {
    let text_norm = normalize(text);
    if text_norm.is_empty() {
        return None;
    }
    let text = text_norm.as_str();

    let format = detect_target_doc_format(text)?;

    // Negations always win (e.g. "don't create a pdf", "without editing the docx")
    if is_negated(text) {
        return None;
    }

    // Pure definition or explanation queries
    if is_informational_request(text) {
        return None;
    }

    let has_action = has_action_intent(text, format);
    let is_read_only = is_read_or_inspect_operation(text);

    // If it's a read/inspect request without any create/edit/export action, ignore
    if is_read_only && !has_action {
        return None;
    }

    if has_action {
        Some(format)
    } else {
        None
    }
}

fn build_directive(format: DocFormat) -> String {
    match format {
        DocFormat::Pdf => {
            "Directive (PDF): Create or modify the requested PDF as a real, valid PDF artifact. Available methods include Python PDF libraries, HTML/CSS rendered to PDF, or other available PDF tools. Choose the method best suited to the task, execute it through the available tools, and verify the resulting PDF before reporting completion.".to_string()
        }
        DocFormat::Docx => {
            "Directive (DOCX): Create or modify the requested Word document as a real, valid, editable DOCX artifact. Available methods include Python document libraries or Windows Word automation such as COM. Choose the method best suited to the task, execute it through the available tools, and verify the resulting DOCX before reporting completion.".to_string()
        }
        DocFormat::Pptx => {
            "Directive (PPTX): Create or modify the requested PowerPoint presentation as a real, valid, editable PPTX artifact. Available methods include Python PowerPoint libraries or Windows PowerPoint automation such as COM. Choose the method best suited to the task, execute it through the available tools, and verify the resulting PPTX before reporting completion.".to_string()
        }
        DocFormat::Xlsx => {
            "Directive (XLSX): Create or modify the requested Excel workbook as a real, valid, editable XLSX artifact. Available methods include Python spreadsheet libraries or Windows Excel automation such as COM. Choose the method best suited to the task, execute it through the available tools, and verify the resulting XLSX before reporting completion.".to_string()
        }
        DocFormat::Xml => {
            "Directive (XML): Create or modify the requested XML as valid, well-formed XML matching the requested structure. Available methods include direct file operations or Python XML libraries. Choose the method best suited to the task and verify the resulting XML before reporting completion.".to_string()
        }
        DocFormat::Csv => {
            "Directive (CSV): Create or modify the requested CSV as a valid structured CSV file. Available methods include direct file operations or Python CSV/data-processing libraries. Preserve the requested columns and data, and verify the resulting CSV before reporting completion.".to_string()
        }
    }
}

// -----------------------------------------------------------------------------
// Format Detection with Target Precedence
// -----------------------------------------------------------------------------

fn normalize(input: &str) -> String {
    input
        .trim()
        .to_lowercase()
        .replace(['\n', '\r', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Detects the intended target format. In multi-format queries (e.g. "fix report.docx and export as PDF"),
/// the destination/target format takes precedence.
fn detect_target_doc_format(text: &str) -> Option<DocFormat> {
    const TARGET_MARKERS: &[&str] = &[
        "export as ",
        "export it as ",
        "export to ",
        "export it to ",
        "convert to ",
        "convert it to ",
        "convert into ",
        "convert it into ",
        "save as ",
        "save it as ",
        "save to ",
        "turn into ",
        "turn it into ",
        "turn to ",
        "as a ",
        "as an ",
        "as ",
        "into a ",
        "into an ",
        "into ",
        "to a ",
        "to an ",
        "to ",
    ];

    // 1. Look for explicit target export/conversion phrases
    for marker in TARGET_MARKERS {
        if let Some(pos) = text.rfind(marker) {
            let tail = &text[pos + marker.len()..];
            if let Some(target_fmt) = detect_format_in_segment(tail) {
                return Some(target_fmt);
            }
        }
    }

    // 2. Single format or standard detection
    detect_format_in_segment(text)
}

fn detect_format_in_segment(text: &str) -> Option<DocFormat> {
    let tokens: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric() && c != '.')
        .filter(|t| !t.is_empty())
        .collect();

    // PDF
    if tokens.contains(&"pdf") || tokens.iter().any(|t| t.ends_with(".pdf")) {
        return Some(DocFormat::Pdf);
    }

    // Word / DOCX
    if tokens.contains(&"docx")
        || tokens.iter().any(|t| t.ends_with(".docx"))
        || text.contains("word doc")
        || text.contains("word document")
        || text.contains("ms word")
    {
        return Some(DocFormat::Docx);
    }

    // PowerPoint / PPTX
    if tokens.contains(&"pptx")
        || tokens.contains(&"ppt")
        || tokens.iter().any(|t| t.ends_with(".pptx") || t.ends_with(".ppt"))
        || text.contains("powerpoint")
        || text.contains("presentation")
        || text.contains("slide deck")
        || text.contains("slideshow")
        || (tokens.contains(&"slides") && !tokens.contains(&"google"))
    {
        return Some(DocFormat::Pptx);
    }

    // Excel / XLSX
    if tokens.contains(&"xlsx")
        || tokens.contains(&"xls")
        || tokens.iter().any(|t| t.ends_with(".xlsx") || t.ends_with(".xls"))
        || text.contains("excel")
        || text.contains("spreadsheet")
        || text.contains("workbook")
    {
        return Some(DocFormat::Xlsx);
    }

    // XML
    if tokens.contains(&"xml") || tokens.iter().any(|t| t.ends_with(".xml")) {
        return Some(DocFormat::Xml);
    }

    // CSV
    if tokens.contains(&"csv") || tokens.iter().any(|t| t.ends_with(".csv")) {
        return Some(DocFormat::Csv);
    }

    None
}

// -----------------------------------------------------------------------------
// Intent Filters
// -----------------------------------------------------------------------------

fn is_negated(text: &str) -> bool {
    const NEGATIONS: &[&str] = &[
        "don't create", "do not create", "dont create", "not create",
        "don't make", "do not make", "dont make", "not make",
        "don't generate", "do not generate", "dont generate", "not generate",
        "don't build", "do not build", "dont build", "not build",
        "don't write", "do not write", "dont write", "not write",
        "don't edit", "do not edit", "dont edit", "not edit",
        "don't modify", "do not modify", "dont modify", "not modify",
        "no pdf", "no docx", "no pptx", "no excel",
        "without creating", "without making", "without generating", "without modifying",
    ];

    NEGATIONS.iter().any(|phrase| text.contains(phrase))
}

fn is_informational_request(text: &str) -> bool {
    const INFO_PREFIXES: &[&str] = &[
        "what is ", "what are ", "what does ", "how does ", "how do ",
        "why use ", "why is ", "explain ", "tell me about ", "difference between ",
    ];

    INFO_PREFIXES.iter().any(|prefix| text.starts_with(prefix))
}

fn is_read_or_inspect_operation(text: &str) -> bool {
    const READ_OPS: &[&str] = &[
        "read", "open", "view", "show", "display", "summarize", "summary of",
        "analyze", "analysis of", "extract", "parse", "inspect", "examine",
        "check", "search", "find", "where is", "where are", "locate",
        "print", "preview", "look at", "look inside", "what is inside",
        "tell me what's in", "tell me what is in",
    ];

    READ_OPS.iter().any(|op| {
        text.starts_with(op)
            || text.contains(&format!(" {} ", op))
            || text.contains(&format!(" {}.", op))
            || text.contains(&format!(" {}?", op))
            || text.contains(&format!(" {}!", op))
    })
}

fn has_action_intent(text: &str, format: DocFormat) -> bool {
    const ACTION_VERBS: &[&str] = &[
        "create", "make", "generate", "build", "write", "produce", "compose", "design", "draft",
        "export", "convert", "compile", "render", "edit", "modify", "update", "change", "fix",
        "append", "insert", "replace", "correct", "adjust", "revise", "alter", "format",
    ];

    const ACTION_PHRASES: &[&str] = &[
        "add to", "add a slide to", "add a row to", "add a column to", "remove from",
        "delete from", "in existing", "to existing", "into a", "to a",
    ];

    let has_verb = ACTION_VERBS.iter().any(|verb| contains_word(text, verb));
    let has_phrase = ACTION_PHRASES.iter().any(|phrase| text.contains(phrase));

    let fmt_str = match format {
        DocFormat::Pdf => "pdf",
        DocFormat::Docx => "docx",
        DocFormat::Pptx => "presentation",
        DocFormat::Xlsx => "excel",
        DocFormat::Xml => "xml",
        DocFormat::Csv => "csv",
    };

    let has_format_phrase = text.contains(&format!("new {}", fmt_str))
        || text.contains(&format!("a {}", fmt_str))
        || text.contains(&format!("to {}", fmt_str))
        || text.contains(&format!("as {}", fmt_str))
        || text.contains(&format!("into {}", fmt_str))
        || text.starts_with(&format!("{} on ", fmt_str))
        || text.starts_with(&format!("{} about ", fmt_str))
        || text.starts_with(&format!("{} for ", fmt_str));

    has_verb || has_phrase || has_format_phrase
}

fn contains_word(text: &str, target: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .any(|w| w == target)
}

// -----------------------------------------------------------------------------
// Tests
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_target_format_precedence() {
        // Multi-format queries: target output format must win!
        assert_eq!(
            detect_doc_format_intent("Fix report.docx and export it as PDF"),
            Some(DocFormat::Pdf)
        );
        assert_eq!(
            detect_doc_format_intent("Convert data.csv to an Excel sheet"),
            Some(DocFormat::Xlsx)
        );
        assert_eq!(
            detect_doc_format_intent("Take slides from deck.pptx and save as PDF"),
            Some(DocFormat::Pdf)
        );
        assert_eq!(
            detect_doc_format_intent("Read report.pdf and write a summary into notes.docx"),
            Some(DocFormat::Docx)
        );
        assert_eq!(
            detect_doc_format_intent("Export config.xml to data.csv"),
            Some(DocFormat::Csv)
        );
    }

    #[test]
    fn test_create_and_edit_intents() {
        // PDF
        assert_eq!(detect_doc_format_intent("create pdf about AI"), Some(DocFormat::Pdf));
        assert_eq!(detect_doc_format_intent("modify the existing pdf"), Some(DocFormat::Pdf));
        assert_eq!(detect_doc_format_intent("export this as pdf"), Some(DocFormat::Pdf));

        // DOCX
        assert_eq!(detect_doc_format_intent("create a Word document"), Some(DocFormat::Docx));
        assert_eq!(detect_doc_format_intent("fix the title spacing in report.docx"), Some(DocFormat::Docx));
        assert_eq!(detect_doc_format_intent("update sales.docx with new data"), Some(DocFormat::Docx));

        // PPTX
        assert_eq!(detect_doc_format_intent("create a PowerPoint"), Some(DocFormat::Pptx));
        assert_eq!(detect_doc_format_intent("add a slide to deck.pptx"), Some(DocFormat::Pptx));
        assert_eq!(detect_doc_format_intent("make a presentation about AI"), Some(DocFormat::Pptx));

        // XLSX
        assert_eq!(detect_doc_format_intent("create an Excel sheet"), Some(DocFormat::Xlsx));
        assert_eq!(detect_doc_format_intent("update formula in sheet.xlsx"), Some(DocFormat::Xlsx));
        assert_eq!(detect_doc_format_intent("generate an Excel workbook"), Some(DocFormat::Xlsx));

        // XML
        assert_eq!(detect_doc_format_intent("create XML for this data"), Some(DocFormat::Xml));
        assert_eq!(detect_doc_format_intent("update the xml schema in config.xml"), Some(DocFormat::Xml));

        // CSV
        assert_eq!(detect_doc_format_intent("create a csv with sales data"), Some(DocFormat::Csv));
        assert_eq!(detect_doc_format_intent("append new rows to data.csv"), Some(DocFormat::Csv));
    }

    #[test]
    fn test_read_operations_ignored() {
        assert_eq!(detect_doc_format_intent("read invoice.pdf"), None);
        assert_eq!(detect_doc_format_intent("open report.docx"), None);
        assert_eq!(detect_doc_format_intent("view deck.pptx"), None);
        assert_eq!(detect_doc_format_intent("summarize financial.xlsx"), None);
        assert_eq!(detect_doc_format_intent("extract data from config.xml"), None);
        assert_eq!(detect_doc_format_intent("search for names in users.csv"), None);
        assert_eq!(detect_doc_format_intent("where is my resume.pdf?"), None);
    }

    #[test]
    fn test_informational_ignored() {
        assert_eq!(detect_doc_format_intent("what is a pdf"), None);
        assert_eq!(detect_doc_format_intent("what is docx format"), None);
        assert_eq!(detect_doc_format_intent("how does xml work"), None);
        assert_eq!(detect_doc_format_intent("explain csv files"), None);
    }

    #[test]
    fn test_negations_ignored() {
        assert_eq!(detect_doc_format_intent("don't create a pdf"), None);
        assert_eq!(detect_doc_format_intent("do not modify the docx"), None);
        assert_eq!(detect_doc_format_intent("without generating a pptx"), None);
        assert_eq!(detect_doc_format_intent("no excel sheet"), None);
    }

    #[test]
    fn test_directives_content() {
        let pdf = detect_task_directive("create a pdf report").unwrap();
        assert!(pdf.contains("Directive (PDF):"));
        assert!(pdf.contains("Python PDF libraries"));
        assert!(pdf.contains("HTML/CSS rendered to PDF"));

        let docx = detect_task_directive("fix the title spacing in report.docx").unwrap();
        assert!(docx.contains("Directive (DOCX):"));
        assert!(docx.contains("Python document libraries"));
        assert!(docx.contains("Windows Word automation such as COM"));

        let pptx = detect_task_directive("create a presentation on AI").unwrap();
        assert!(pptx.contains("Directive (PPTX):"));
        assert!(pptx.contains("Python PowerPoint libraries"));
        assert!(pptx.contains("PowerPoint automation such as COM"));

        let xlsx = detect_task_directive("create an excel spreadsheet").unwrap();
        assert!(xlsx.contains("Directive (XLSX):"));
        assert!(xlsx.contains("Python spreadsheet libraries"));
        assert!(xlsx.contains("Excel automation such as COM"));

        let xml = detect_task_directive("generate config.xml").unwrap();
        assert!(xml.contains("Directive (XML):"));
        assert!(xml.contains("direct file operations or Python XML libraries"));

        let csv = detect_task_directive("create users.csv").unwrap();
        assert!(csv.contains("Directive (CSV):"));
        assert!(csv.contains("direct file operations or Python CSV"));
    }
}
