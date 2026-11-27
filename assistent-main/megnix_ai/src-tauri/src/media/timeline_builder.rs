// src-tauri/src/media/timeline_builder.rs

pub struct TimelineBuilder;

impl TimelineBuilder {
    /// Format seconds into MM:SS format
    pub fn format_timestamp(seconds: f64) -> String {
        let mins = (seconds / 60.0).floor() as u32;
        let secs = (seconds % 60.0).round() as u32;
        format!("{:02}:{:02}", mins, secs)
    }

    /// Run a text diff classification between previous and current OCR text
    pub fn diff_ocr(prev: &str, curr: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
        let prev_lines: Vec<String> = prev
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        let curr_lines: Vec<String> = curr
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut modified = Vec::new();

        let mut prev_matched = vec![false; prev_lines.len()];
        let mut curr_matched = vec![false; curr_lines.len()];

        // 1. Exact matches
        for (i, p) in prev_lines.iter().enumerate() {
            for (j, c) in curr_lines.iter().enumerate() {
                if !curr_matched[j] && p == c {
                    prev_matched[i] = true;
                    curr_matched[j] = true;
                    break;
                }
            }
        }

        // 2. Modified lines (similarity > 0.6)
        for (j, c) in curr_lines.iter().enumerate() {
            if curr_matched[j] {
                continue;
            }
            let mut best_match = None;
            let mut best_sim = 0.6;

            for (i, p) in prev_lines.iter().enumerate() {
                if prev_matched[i] {
                    continue;
                }
                let sim = strsim::normalized_levenshtein(p, c);
                if sim > best_sim {
                    best_sim = sim;
                    best_match = Some(i);
                }
            }

            if let Some(i) = best_match {
                prev_matched[i] = true;
                curr_matched[j] = true;
                modified.push(format!("{} → {}", prev_lines[i], c));
            } else {
                added.push(c.clone());
            }
        }

        // 3. Removed lines
        for (i, p) in prev_lines.iter().enumerate() {
            if !prev_matched[i] {
                removed.push(p.clone());
            }
        }

        (added, removed, modified)
    }

    /// Construct a chronological representation combining OCR events and audio transcripts
    pub fn build_timeline(
        ocr_cues: &[(f64, String)], // List of (timestamp_secs, ocr_text)
        audio_transcript: &str,
    ) -> String {
        let mut markdown = String::new();
        markdown.push_str("### [Video Timeline & Understanding]\n\n");

        markdown.push_str("#### 🖼️ Visual Cues (Keyframe OCR)\n");
        if ocr_cues.is_empty() {
            markdown.push_str("*No significant visual changes or text detected in video.*\n");
        } else {
            let mut prev_text = String::new();
            let mut no_change_start_time: Option<f64> = None;

            for (i, (time, text)) in ocr_cues.iter().enumerate() {
                let formatted_time = Self::format_timestamp(*time);
                let current_text_clean = text.trim();

                if i == 0 {
                    // First frame: full details
                    if !current_text_clean.is_empty() {
                        markdown.push_str(&format!(
                            "- **{}** - OCR (Initial Full State):\n  ```text\n  {}\n  ```\n",
                            formatted_time, current_text_clean
                        ));
                    } else {
                        markdown.push_str(&format!(
                            "- **{}** - *Initial scene (no readable text)*\n",
                            formatted_time
                        ));
                    }
                    prev_text = current_text_clean.to_string();
                } else {
                    let (added, removed, modified) = Self::diff_ocr(&prev_text, current_text_clean);

                    if added.is_empty() && removed.is_empty() && modified.is_empty() {
                        if no_change_start_time.is_none() {
                            no_change_start_time = Some(*time);
                        }
                    } else {
                        // If we had accumulated no-change seconds, output them first
                        if let Some(start_time) = no_change_start_time {
                            let duration = *time - start_time;
                            if duration >= 1.0 {
                                markdown.push_str(&format!(
                                    "  *... No OCR changes for {:.0} seconds ...*\n",
                                    duration
                                ));
                            }
                            no_change_start_time = None;
                        }

                        markdown.push_str(&format!("- **{}** -\n", formatted_time));
                        if !added.is_empty() {
                            markdown.push_str(&format!("  * **Added:** `{}`\n", added.join(" | ")));
                        }
                        if !removed.is_empty() {
                            markdown
                                .push_str(&format!("  * **Removed:** `{}`\n", removed.join(" | ")));
                        }
                        if !modified.is_empty() {
                            markdown.push_str(&format!(
                                "  * **Modified:** `{}`\n",
                                modified.join(" | ")
                            ));
                        }

                        prev_text = current_text_clean.to_string();
                    }
                }
            }

            // Flush any remaining no-change duration at the end
            if let Some(start_time) = no_change_start_time {
                if let Some((last_time, _)) = ocr_cues.last() {
                    let duration = last_time - start_time;
                    if duration >= 1.0 {
                        markdown.push_str(&format!(
                            "  *... No OCR changes for {:.0} seconds to end ...*\n",
                            duration
                        ));
                    }
                }
            }
        }

        markdown.push_str("\n#### 🎙️ Speech Transcript\n");
        if audio_transcript.is_empty() {
            markdown.push_str("*No speech detected or transcribed.*\n");
        } else {
            markdown.push_str(&format!("\"{}\"\n", audio_transcript));
        }

        markdown
    }
}
