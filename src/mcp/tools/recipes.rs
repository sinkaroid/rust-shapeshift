use include_dir::Dir;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct RecipeMatch {
    pub guide_file: String,
    pub title: String,
    pub relevance_score: usize,
    pub summary: String,
    pub code_snippet: String,
    pub key_principles: Vec<String>,
    pub trade_offs: Vec<String>,
}

pub fn search_recipes(query: &str, skill_dir: &Dir) -> Vec<RecipeMatch> {
    let query_lower = query.to_lowercase();
    let query_tokens: Vec<&str> = query_lower.split_whitespace().collect();
    let mut matches = Vec::new();

    if let Some(resources_dir) = skill_dir.get_dir("resources") {
        for file in resources_dir.files() {
            let filename = file
                .path()
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if !filename.ends_with(".md") {
                continue;
            }

            let file_text = file.contents_utf8().unwrap_or("");
            let filename_lower = filename.to_lowercase();

            // Calculate match score
            let mut score = 0;
            for token in &query_tokens {
                if filename_lower.contains(token) {
                    score += 10;
                }
                if file_text.to_lowercase().contains(token) {
                    score += 1;
                }
            }

            if score > 0 {
                let (title, summary, snippet, principles, trade_offs) =
                    extract_guide_highlights(file_text);
                matches.push(RecipeMatch {
                    guide_file: format!("resources/{}", filename),
                    title,
                    relevance_score: score,
                    summary,
                    code_snippet: snippet,
                    key_principles: principles,
                    trade_offs,
                });
            }
        }
    }

    matches.sort_by_key(|a| std::cmp::Reverse(a.relevance_score));
    matches.truncate(3); // Return top 3 most relevant matches
    matches
}

pub fn extract_guide_highlights(
    content: &str,
) -> (String, String, String, Vec<String>, Vec<String>) {
    let mut title = "Rust Efficiency Guide".to_string();
    let mut summary = String::new();
    let mut snippet = String::new();
    let mut principles = Vec::new();
    let mut trade_offs = Vec::new();

    let mut in_code_block = false;
    let mut in_tradeoff_section = false;
    let mut code_lines = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if line.starts_with("# ") && title == "Rust Efficiency Guide" {
            title = line.trim_start_matches("# ").trim().to_string();
        } else if line.starts_with("## ") {
            let lower_h = line.to_lowercase();
            in_tradeoff_section = lower_h.contains("trade-off")
                || lower_h.contains("pros")
                || lower_h.contains("when to");
        } else if summary.is_empty()
            && !line.is_empty()
            && !line.starts_with('#')
            && !line.starts_with('-')
        {
            summary = trimmed.to_string();
        } else if line.starts_with("```rust") {
            in_code_block = true;
        } else if in_code_block {
            if line.starts_with("```") {
                in_code_block = false;
                if snippet.is_empty() && !code_lines.is_empty() {
                    snippet = code_lines.join("\n");
                }
            } else if code_lines.len() < 30 {
                code_lines.push(line);
            }
        } else if in_tradeoff_section {
            let is_tradeoff_row = (trimmed.starts_with('|')
                && !trimmed.starts_with("| ---")
                && !trimmed.starts_with("| :---")
                && !trimmed.to_lowercase().contains("| pros"))
                || trimmed.starts_with("- ");
            if is_tradeoff_row && trade_offs.len() < 6 {
                trade_offs.push(trimmed.to_string());
            }
        } else if line.starts_with("- **") && principles.len() < 5 {
            principles.push(line.trim_start_matches("- ").trim().to_string());
        }
    }

    (title, summary, snippet, principles, trade_offs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extracts_trade_offs_from_guide() {
        let sample = "# Sample Guide\nSummary line.\n\n## Trade-Offs: Pros, Cons & When to Skip\n| Pattern | Pros | Cons / Risk | When to Use vs Skip |\n| :--- | :--- | :--- | :--- |\n| Pre-parse slice | Cuts AST RAM 80% | May clip shifted layouts | Use on heavy HTML; skip on <10KB payloads |\n";
        let (title, summary, _, _, trade_offs) = extract_guide_highlights(sample);
        assert_eq!(title, "Sample Guide");
        assert_eq!(summary, "Summary line.");
        assert_eq!(trade_offs.len(), 1);
        assert!(trade_offs[0].contains("Pre-parse slice"));
    }
}
