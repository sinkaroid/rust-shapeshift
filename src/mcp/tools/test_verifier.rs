use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyntheticViolation {
    pub file: String,
    pub line_number: usize,
    pub pattern: String,
    pub code_snippet: String,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTestAudit {
    pub file: String,
    pub is_dom_pruning_test: bool,
    pub score: u8,
    pub has_negative_assertion: bool,
    pub has_fallback_test: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TestFixtureReport {
    pub target_inspected: String,
    pub files_scanned: usize,
    pub fixture_realism_score: u8,
    pub synthetic_placeholders_detected: Vec<SyntheticViolation>,
    pub dual_assertion_coverage: bool,
    pub self_healing_verification: bool,
    pub repo_bloat_and_leak_warnings: Vec<String>,
    pub per_file_audits: Vec<FileTestAudit>,
    pub architectural_verdict: String,
    pub remediation_template: String,
}

const SYNTHETIC_PATTERNS: &[(&str, &str)] = &[
    (
        r#"<div class="item">"#,
        "Generic synthetic item wrapper; lacks production sibling topographies and layout attributes.",
    ),
    (
        r#"<div class="main-content">"#,
        "Generic synthetic container; misses production layout tags, trackers, and dynamic state attributes.",
    ),
    (
        "Card 1",
        "Trivial dummy string literal; fails to test multibyte Unicode, HTML entities, or variable-length typography.",
    ),
    (
        "Card 2",
        "Trivial dummy string literal; does not reflect production payload dynamics.",
    ),
    (
        r#"class="card-title""#,
        "Oversimplified synthetic class; does not reflect production CMS or framework-generated selectors.",
    ),
    (
        r#"<div class="test"#,
        "Artificial test wrapper class; unrepresentative of real production DOM trees.",
    ),
    (
        "dummy-id",
        "Synthetic placeholder ID; will not verify real selector resilience.",
    ),
    (
        "Lorem ipsum",
        "Synthetic placeholder text; does not stress live whitespace, entities, or newline quirks.",
    ),
    (
        "Should be pruned",
        "Synthetic placeholder bloat marker; does not test authentic production footer/related/tracker signatures.",
    ),
    (
        "Test Video",
        "Generic synthetic title literal; replace with authentic captured production snippet.",
    ),
    (
        "Sample Title",
        "Generic synthetic title literal; replace with authentic captured production snippet.",
    ),
];

pub fn verify_test_fixtures(
    target_path: Option<&str>,
    inline_code: Option<&str>,
) -> TestFixtureReport {
    let mut files_scanned = 0;
    let mut violations = Vec::new();
    let mut bloat_and_leak_warnings = Vec::new();
    let mut per_file_audits = Vec::new();

    let target_inspected = target_path
        .unwrap_or(if inline_code.is_some() {
            "<inline_code>"
        } else {
            "tests + src"
        })
        .to_string();

    if let Some(code) = inline_code {
        files_scanned = 1;
        let audit = analyze_code_content(
            "<inline_code>",
            code,
            &mut violations,
            &mut bloat_and_leak_warnings,
        );
        per_file_audits.push(audit);
    } else if let Some(custom) = target_path {
        let root = Path::new(custom);
        if root.is_file() {
            if let Ok(content) = fs::read_to_string(root) {
                files_scanned = 1;
                let audit = analyze_code_content(
                    root.to_str().unwrap_or("file"),
                    &content,
                    &mut violations,
                    &mut bloat_and_leak_warnings,
                );
                per_file_audits.push(audit);
            }
        } else if root.is_dir() {
            scan_dir_recursive(
                root,
                false,
                &mut files_scanned,
                &mut violations,
                &mut bloat_and_leak_warnings,
                &mut per_file_audits,
            );
        }
    } else {
        // Default: scan both `tests/` and `#[cfg(test)]` modules inside `src/`
        let tests_dir = Path::new("tests");
        if tests_dir.is_dir() {
            scan_dir_recursive(
                tests_dir,
                false,
                &mut files_scanned,
                &mut violations,
                &mut bloat_and_leak_warnings,
                &mut per_file_audits,
            );
        }
        let src_dir = Path::new("src");
        if src_dir.is_dir() {
            scan_dir_recursive(
                src_dir,
                true,
                &mut files_scanned,
                &mut violations,
                &mut bloat_and_leak_warnings,
                &mut per_file_audits,
            );
        }
    }

    let (score, dual_assertion_coverage, self_healing_verification, verdict) = if files_scanned == 0
    {
        (
            0,
            false,
            false,
            "NO_TESTS_FOUND: Zero test files or #[cfg(test)] blocks discovered in target workspace."
                .to_string(),
        )
    } else {
        let total: usize = per_file_audits.iter().map(|a| a.score as usize).sum();
        let avg_score = (total / per_file_audits.len().max(1)) as u8;
        let min_score = per_file_audits
            .iter()
            .map(|a| a.score)
            .min()
            .unwrap_or(avg_score);
        // Prevent 1 compliant file from masking broken/synthetic DOM test files
        let combined = ((avg_score as usize + min_score as usize) / 2)
            .saturating_sub((bloat_and_leak_warnings.len() * 10).min(30))
            as u8;

        let dom_files: Vec<&FileTestAudit> = per_file_audits
            .iter()
            .filter(|a| a.is_dom_pruning_test)
            .collect();
        let dual_cov = if dom_files.is_empty() {
            per_file_audits.iter().any(|a| a.has_negative_assertion)
        } else {
            dom_files.iter().all(|a| a.has_negative_assertion)
        };
        let fallback_cov = if dom_files.is_empty() {
            true
        } else {
            dom_files.iter().all(|a| a.has_fallback_test)
        };

        let verdict = if combined >= 85
            && violations.is_empty()
            && bloat_and_leak_warnings.is_empty()
        {
            "EXEMPLARY: Test suite exercises authentic real-world cases with per-file dual assertions, adaptive fallback coverage (for DOM slicers), and zero leak/bloat issues.".to_string()
        } else if combined >= 55 {
            "VULNERABLE: Some test files lack negative bloat assertions, adaptive fallback checks, or rely on simplified HTML mocks.".to_string()
        } else {
            "UNACCEPTABLE: Synthetic placeholders, missing DOM invariants, or repo bloat/leak hazards detected.".to_string()
        };

        (combined, dual_cov, fallback_cov, verdict)
    };

    let template = r##"// Production-Grade Compact Inline Real Fixture Invariant Test Template
// (Prefer trimmed real production DOM inline in #[cfg(test)] over dumping large .html files into git,
//  and never commit private domains, internal APIs, or real proxy IPs — sanitize to example.com / 203.0.113.0/24.)
#[test]
fn test_extractor_against_real_production_fixture() {
    // 1. Compact trimmed real DOM preserving live class hierarchy, bloat markers, and footer
    let fixture = r#"
        <html><body>
            <div class="gallery_right"><div class="info"><h1>Production Sample</h1></div></div>
            <div class="related_galleries"><a href="/gallery/999/">Related Bloat</a></div>
            <footer class="footer-wrap"><script src="https://cdn.example.com/t.js"></script></footer>
        </body></html>
    "#;

    // 2. Positive assertion: verified item extraction via static LazyLock selectors
    let (pruned, extracted) = extract_main_content(fixture).expect("Must extract production payload");
    assert!(pruned.len() < fixture.len(), "Slicing must truncate trailing bloat");
    assert!(!extracted.title.is_empty(), "Extracted title must not be empty");

    // 3. Negative invariant: severed trailing bloat
    assert!(!pruned.contains("related_galleries"), "Related carousel bloat must be severed");
    assert!(!pruned.contains("footer-wrap"), "Footer markup must not leak into sliced parse");

    // 4. Zero-downgrade adaptive self-healing fallback test (only when pruned.len() < raw.len())
    let truncated_fixture = "<html><body><div id='incomplete'>Partial Stream</div></body></html>";
    let fallback = extract_main_content(truncated_fixture);
    assert!(fallback.is_ok(), "Must gracefully fallback when sliced boundary is missing");
}
"##
    .to_string();

    TestFixtureReport {
        target_inspected,
        files_scanned,
        fixture_realism_score: score,
        synthetic_placeholders_detected: violations,
        dual_assertion_coverage,
        self_healing_verification,
        repo_bloat_and_leak_warnings: bloat_and_leak_warnings,
        per_file_audits,
        architectural_verdict: verdict,
        remediation_template: template,
    }
}

fn scan_dir_recursive(
    dir: &Path,
    require_test_attr: bool,
    scanned: &mut usize,
    violations: &mut Vec<SyntheticViolation>,
    bloat_and_leak_warnings: &mut Vec<String>,
    per_file_audits: &mut Vec<FileTestAudit>,
) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan_dir_recursive(
                    &path,
                    require_test_attr,
                    scanned,
                    violations,
                    bloat_and_leak_warnings,
                    per_file_audits,
                );
            } else if path
                .extension()
                .is_some_and(|ext| ext == "html" || ext == "htm")
            {
                if let Ok(meta) = fs::metadata(&path) {
                    let kb = meta.len() / 1024;
                    bloat_and_leak_warnings.push(format!(
                        "Repo bloat warning: '{}' ({kb} KB) committed as raw HTML file; prefer compact trimmed real DOM inline in #[cfg(test)].",
                        path.display()
                    ));
                }
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && let Ok(content) = fs::read_to_string(&path)
            {
                let has_tests = content.contains("#[cfg(test)]")
                    || content.contains("#[test]")
                    || content.contains("#[tokio::test]");
                if require_test_attr && !has_tests {
                    continue;
                }
                *scanned += 1;
                let test_slice = if require_test_attr {
                    extract_test_section(&content)
                } else {
                    content.as_str()
                };
                if test_slice.contains("verify_test_fixtures(") {
                    continue;
                }
                let audit = analyze_code_content(
                    path.to_str().unwrap_or("file"),
                    test_slice,
                    violations,
                    bloat_and_leak_warnings,
                );
                per_file_audits.push(audit);
            }
        }
    }
}

fn extract_test_section(content: &str) -> &str {
    if let Some(pos) = content.find("#[cfg(test)]") {
        content.get(pos..).unwrap_or(content)
    } else {
        content
    }
}

fn analyze_code_content(
    file_path: &str,
    content: &str,
    violations: &mut Vec<SyntheticViolation>,
    bloat_and_leak_warnings: &mut Vec<String>,
) -> FileTestAudit {
    let mut file_violations = 0usize;
    let mut has_negative = false;
    let mut has_fallback = false;
    let mut notes = Vec::new();

    let is_dom_pruning_test = content.contains("Html::parse_document")
        || content.contains("prune_")
        || content.contains("slice_")
        || content.contains("<html")
        || content.contains("<div")
        || content.contains("<footer");

    for (line_idx, line) in content.lines().enumerate() {
        for &(pattern, rationale) in SYNTHETIC_PATTERNS {
            if line.contains(pattern) {
                file_violations += 1;
                violations.push(SyntheticViolation {
                    file: file_path.to_string(),
                    line_number: line_idx + 1,
                    pattern: pattern.to_string(),
                    code_snippet: line.trim().to_string(),
                    rationale: rationale.to_string(),
                });
            }
        }

        // Check for negative assertions (!contains, assert!(!...), assert_ne!)
        if line.contains("assert_ne!") {
            has_negative = true;
        } else if let Some(pos) = line.find("assert!(")
            && let Some(after) = line.get(pos + 8..)
        {
            let inner = after.trim_start();
            if inner.starts_with('!') || inner.contains("!=") {
                has_negative = true;
            }
        }

        // Check for fallback / truncated tests
        if line.contains("fallback")
            || line.contains("truncated")
            || line.contains("premature")
            || line.contains("empty")
            || line.contains("malformed")
        {
            has_fallback = true;
        }

        // Check potential sensitive IP/credential leak in tests
        if let Some(suspect) = find_suspicious_literal(line) {
            bloat_and_leak_warnings.push(format!(
                "{file_path}:{}: Potential non-RFC5737 IP or sensitive literal '{suspect}' in tests; use 203.0.113.0/24 or example.com.",
                line_idx + 1
            ));
        }
    }

    // Detect toy/tiny HTML mock in DOM tests (missing realistic attributes like class=/data-/href=/src=)
    if is_dom_pruning_test {
        let html_lines = content
            .lines()
            .filter(|l| l.contains('<') && l.contains('>'))
            .count();
        let has_real_attrs = content.contains("href=")
            || content.contains("src=")
            || content.contains("data-")
            || content.contains("property=")
            || content.contains("rel=");
        if html_lines > 0 && html_lines < 4 && !has_real_attrs {
            notes.push(
                "DOM test uses minimal toy HTML without realistic attributes (href/src/data-*)"
                    .to_string(),
            );
            file_violations += 1;
        }
    }

    let mut score: u8 = 100;
    let synthetic_penalty = (file_violations * 20).min(60) as u8;
    score = score.saturating_sub(synthetic_penalty);

    if is_dom_pruning_test {
        if !has_negative {
            score = score.saturating_sub(25);
            notes.push(
                "Missing negative bloat severance assertion (e.g. assert!(!pruned.contains(...)))"
                    .to_string(),
            );
        }
        if !has_fallback {
            score = score.saturating_sub(15);
            notes.push("Missing adaptive fallback / premature-marker edge test".to_string());
        }
    } else if !has_negative {
        notes.push("Non-DOM test: consider adding negative/error-case assertions too".to_string());
    }

    FileTestAudit {
        file: file_path.to_string(),
        is_dom_pruning_test,
        score,
        has_negative_assertion: has_negative,
        has_fallback_test: has_fallback,
        notes,
    }
}

fn find_suspicious_literal(line: &str) -> Option<&'static str> {
    if line.contains("ghp_") || line.contains("sk_live_") || line.contains("xoxb-") {
        return Some("secret_token_prefix");
    }
    // Check for raw IPv4:port literals outside RFC 5737 / loopback / 0.0.0.0 / Chrome UA versions
    if line.contains("120.0.0.0")
        || line.contains("127.0.0.1")
        || line.contains("0.0.0.0")
        || line.contains("203.0.113.")
        || line.contains("198.51.100.")
        || line.contains("192.0.2.")
    {
        return None;
    }
    // Heuristic: look for `://` followed by optional `user:pass@` and `ip:port`
    if let Some(idx) = line.find("://")
        && let Some(rest) = line.get(idx + 3..)
    {
        let authority = rest.split(['/', '"', '\'', ' ']).next().unwrap_or("");
        let host = authority.rsplit('@').next().unwrap_or("");
        if let Some((ip_part, port_part)) = host.split_once(':')
            && !port_part.is_empty()
            && port_part.chars().all(|c| c.is_ascii_digit())
            && ip_part.split('.').count() == 4
            && ip_part
                .split('.')
                .all(|seg| !seg.is_empty() && seg.chars().all(|c| c.is_ascii_digit()))
        {
            return Some("raw_ip_with_port");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_synthetic_placeholders() {
        let code = r##"
            #[test]
            fn test_foo() {
                let html = r#"<div class="main-content"><div class="item">Card 1</div></div>"#;
                assert!(html.contains("Card 1"));
            }
        "##;
        let report = verify_test_fixtures(None, Some(code));
        assert!(report.fixture_realism_score < 60);
        assert!(!report.synthetic_placeholders_detected.is_empty());
        assert!(!report.dual_assertion_coverage);
    }

    #[test]
    fn test_detects_should_be_pruned_and_ip_leak() {
        let code = r##"
            #[test]
            fn test_mock_with_leak() {
                let proxy = "http://user:pass@198.18.0.42:8080";
                let html = r#"<div class="huge-unneeded-tags">Should be pruned</div>"#;
                assert!(html.contains("Should be pruned"));
            }
        "##;
        let report = verify_test_fixtures(None, Some(code));
        assert!(
            report
                .synthetic_placeholders_detected
                .iter()
                .any(|v| v.pattern == "Should be pruned")
        );
        assert!(!report.repo_bloat_and_leak_warnings.is_empty());
        assert!(report.fixture_realism_score < 70);
    }

    #[test]
    fn test_non_dom_unit_test_not_penalized_for_dom_fallback() {
        let code = r#"
            #[test]
            fn test_is_valid_id() {
                assert!(is_valid_id("video.abc123/slug"));
                assert!(!is_valid_id("../etc/passwd"));
            }
        "#;
        let report = verify_test_fixtures(None, Some(code));
        assert_eq!(report.fixture_realism_score, 100);
        assert!(report.dual_assertion_coverage);
    }

    #[test]
    fn test_real_fixture_compliant() {
        let code = r##"
            #[test]
            fn test_compliant() {
                let html = r#"
                    <html><body>
                        <div class="gallery_right"><a href="/v/1" data-id="1">Real Title</a></div>
                        <div class="related-carousel"><a href="/v/2">Related</a></div>
                        <footer class="footer-wrap">Footer</footer>
                    </body></html>
                "#;
                let res = parse_dom(html).unwrap();
                assert_eq!(res.items.len(), 5);
                assert!(!res.body.contains("related-carousel"));
                // test fallback on truncated
                let fallback = parse_dom("truncated");
                assert!(fallback.is_ok());
            }
        "##;
        let report = verify_test_fixtures(None, Some(code));
        assert!(report.fixture_realism_score >= 90);
        assert!(report.dual_assertion_coverage);
        assert!(report.self_healing_verification);
    }
}
