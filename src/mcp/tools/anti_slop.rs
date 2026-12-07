use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntiSlopFinding {
    pub severity: String,
    pub category: String,
    pub file: String,
    pub line: usize,
    pub title: String,
    pub impact: String,
    pub recommendation: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AntiSlopMetrics {
    pub unwrap_expect_count: usize,
    pub panic_macro_count: usize,
    pub undocumented_unsafe_count: usize,
    pub unchecked_indexing_count: usize,
    pub value_erasure_count: usize,
    pub hot_clone_count: usize,
    pub silent_error_swallow_count: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AntiSlopReport {
    pub anti_slop_score: u32,
    pub grade: String,
    pub files_scanned: usize,
    pub crate_root_lock_present: bool,
    pub metrics: AntiSlopMetrics,
    pub findings: Vec<AntiSlopFinding>,
    pub recommended_crate_lints: String,
    pub summary: String,
}

const RECOMMENDED_CRATE_LINTS: &str = r#"#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::undocumented_unsafe_blocks,
        clippy::indexing_slicing
    )
)]"#;

pub fn detect_anti_slop(file_path: Option<&str>, code_snippet: Option<&str>) -> AntiSlopReport {
    let mut findings = Vec::new();
    let mut metrics = AntiSlopMetrics::default();
    let mut files_scanned = 0usize;
    let mut saw_crate_root = false;
    let mut crate_root_lock_present = false;

    if let Some(code) = code_snippet {
        files_scanned = 1;
        let lines: Vec<&str> = code.lines().collect();
        let runtime_end = runtime_end_index(&lines);
        let runtime_lines = window_lines(&lines, 0, runtime_end);
        let (is_root, has_lock) = scan_runtime_anti_slop(
            "<inline_snippet>",
            runtime_lines,
            &mut findings,
            &mut metrics,
        );
        if is_root {
            saw_crate_root = true;
            crate_root_lock_present = has_lock;
        }
    } else {
        let target = file_path.unwrap_or(".");
        let path = Path::new(target);
        if path.is_file() {
            inspect_rust_file(
                path,
                &mut findings,
                &mut metrics,
                &mut files_scanned,
                &mut saw_crate_root,
                &mut crate_root_lock_present,
            );
        } else if path.is_dir() {
            let src_dir = path.join("src");
            let scan_root = if src_dir.exists() {
                src_dir.as_path()
            } else {
                path
            };
            scan_dir_recursive(
                scan_root,
                &mut findings,
                &mut metrics,
                &mut files_scanned,
                &mut saw_crate_root,
                &mut crate_root_lock_present,
            );
        }
    }

    if !saw_crate_root && code_snippet.is_some() {
        crate_root_lock_present = false;
    }

    let critical = findings.iter().filter(|f| f.severity == "CRITICAL").count();
    let high = findings.iter().filter(|f| f.severity == "HIGH").count();
    let medium = findings.iter().filter(|f| f.severity == "MEDIUM").count();

    let penalty = (critical * 20) + (high * 12) + (medium * 6);
    let anti_slop_score = if penalty >= 100 {
        0
    } else {
        100 - penalty as u32
    };

    let grade = if anti_slop_score >= 90 && critical == 0 && high == 0 {
        "CLEAN"
    } else if anti_slop_score >= 65 {
        "WARN"
    } else {
        "SLOP_DETECTED"
    }
    .to_string();

    let summary = if findings.is_empty() {
        format!(
            "CLEAN ({anti_slop_score}/100 across {files_scanned} file(s)): Zero runtime Rust slop patterns detected. Consult anti_slop_architecture_and_lint_discipline.md for full guidelines."
        )
    } else {
        format!(
            "{grade} ({anti_slop_score}/100 across {files_scanned} file(s)): Detected {} finding(s) — unwrap/expect: {}, panic!(): {}, undocumented unsafe: {}, unchecked slicing: {}, Value erasure: {}, hot-loop clones: {}, silent swallows/eprintln: {}.",
            findings.len(),
            metrics.unwrap_expect_count,
            metrics.panic_macro_count,
            metrics.undocumented_unsafe_count,
            metrics.unchecked_indexing_count,
            metrics.value_erasure_count,
            metrics.hot_clone_count,
            metrics.silent_error_swallow_count,
        )
    };

    AntiSlopReport {
        anti_slop_score,
        grade,
        files_scanned,
        crate_root_lock_present,
        metrics,
        findings,
        recommended_crate_lints: RECOMMENDED_CRATE_LINTS.to_string(),
        summary,
    }
}

fn scan_dir_recursive(
    dir: &Path,
    findings: &mut Vec<AntiSlopFinding>,
    metrics: &mut AntiSlopMetrics,
    files_scanned: &mut usize,
    saw_crate_root: &mut bool,
    crate_root_lock_present: &mut bool,
) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name == "target" || name == ".git" || name == "node_modules" {
                    continue;
                }
                scan_dir_recursive(
                    &p,
                    findings,
                    metrics,
                    files_scanned,
                    saw_crate_root,
                    crate_root_lock_present,
                );
            } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                inspect_rust_file(
                    &p,
                    findings,
                    metrics,
                    files_scanned,
                    saw_crate_root,
                    crate_root_lock_present,
                );
            }
        }
    }
}

fn inspect_rust_file(
    file: &Path,
    findings: &mut Vec<AntiSlopFinding>,
    metrics: &mut AntiSlopMetrics,
    files_scanned: &mut usize,
    saw_crate_root: &mut bool,
    crate_root_lock_present: &mut bool,
) {
    let file_display = file.display().to_string();
    if file_display.ends_with("audit.rs") || file_display.ends_with("anti_slop.rs") {
        return;
    }

    if let Ok(content) = fs::read_to_string(file) {
        *files_scanned += 1;
        let lines: Vec<&str> = content.lines().collect();
        let runtime_end = runtime_end_index(&lines);
        let runtime_lines = window_lines(&lines, 0, runtime_end);
        let (is_root, has_lock) =
            scan_runtime_anti_slop(&file_display, runtime_lines, findings, metrics);
        if is_root {
            if !*saw_crate_root {
                *crate_root_lock_present = has_lock;
            } else {
                *crate_root_lock_present &= has_lock;
            }
            *saw_crate_root = true;
        }
    }
}

pub(crate) fn runtime_end_index(lines: &[&str]) -> usize {
    lines
        .iter()
        .position(|l| l.trim() == "#[cfg(test)]")
        .unwrap_or(lines.len())
}

pub(crate) fn window_lines<'a>(lines: &'a [&'a str], start: usize, end: usize) -> &'a [&'a str] {
    let clamped_start = start.min(lines.len());
    let clamped_end = end.min(lines.len()).max(clamped_start);
    lines.get(clamped_start..clamped_end).unwrap_or(&[])
}

pub(crate) fn is_non_code_line(trimmed: &str) -> bool {
    trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('"')
}

pub(crate) fn has_code_token(line: &str, token: &str) -> bool {
    strip_quoted_and_comments(line).contains(token)
}

fn detect_multiline_raw_open(trimmed: &str) -> Option<(&'static str, &'static str)> {
    if trimmed.contains("r###\"") {
        Some(("r###\"", "\"###"))
    } else if trimmed.contains("r##\"") {
        Some(("r##\"", "\"##"))
    } else if trimmed.contains("r#\"") {
        Some(("r#\"", "\"#"))
    } else {
        None
    }
}

fn strip_quoted_and_comments(line: &str) -> String {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut prev_slash = false;
    let mut code_buf = String::with_capacity(line.len());

    for ch in line.chars() {
        if escaped {
            escaped = false;
            prev_slash = false;
            continue;
        }
        if in_quotes {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        if ch == '/' && prev_slash {
            let _ = code_buf.pop();
            break;
        }
        prev_slash = ch == '/';
        if ch == '"' {
            in_quotes = true;
            continue;
        }
        code_buf.push(ch);
    }

    code_buf
}

fn has_unchecked_slice_token(code_only: &str) -> bool {
    let has_dyn_str_slice = code_only.contains("&html[..")
        || code_only.contains("&html_str[..")
        || code_only.contains("&raw_html[..")
        || code_only.contains("&body[..")
        || code_only.contains("&text[..")
        || code_only.contains("&line[..");
    let has_direct_idx = code_only.contains("parts[")
        || code_only.contains("items[idx]")
        || code_only.contains("cap[1]")
        || code_only.contains("captures[1]");

    (has_dyn_str_slice || has_direct_idx) && !code_only.contains(".get(")
}

/// Scans non-test Rust source lines for Anti-Slop violations and updates aggregate counts.
/// Returns `(is_crate_root, has_full_5_lint_lock)`.
pub(crate) fn scan_runtime_anti_slop(
    file_display: &str,
    runtime_lines: &[&str],
    findings: &mut Vec<AntiSlopFinding>,
    metrics: &mut AntiSlopMetrics,
) -> (bool, bool) {
    let runtime_src = runtime_lines.join("\n");
    let is_crate_root = file_display.ends_with("main.rs") || file_display.ends_with("lib.rs");
    let is_cli_or_mcp_infra = file_display.ends_with("main.rs")
        || file_display.ends_with("xtask.rs")
        || file_display.contains("mcp");

    let has_full_lock = runtime_src.contains("clippy::unwrap_used")
        && runtime_src.contains("clippy::expect_used")
        && runtime_src.contains("clippy::panic")
        && runtime_src.contains("clippy::undocumented_unsafe_blocks")
        && runtime_src.contains("clippy::indexing_slicing");

    if is_crate_root && runtime_src.contains("clippy::unwrap_used") && !has_full_lock {
        findings.push(AntiSlopFinding {
            severity: "MEDIUM".to_string(),
            category: "crate_lint_lock".to_string(),
            file: file_display.to_string(),
            line: 1,
            title: "Incomplete crate-root Anti-Slop lint lock".to_string(),
            impact: "Blocking only unwrap_used/expect_used leaves panic!(), undocumented unsafe, and unchecked slice indexing open to slop".to_string(),
            recommendation: "Enforce #![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing))]".to_string(),
        });
    }

    let mut reported_unwrap = false;
    let mut reported_panic = false;
    let mut reported_unsafe = false;
    let mut reported_slice = false;
    let mut reported_eprintln = false;
    let mut reported_let_discard = false;
    let mut reported_loop_clone = false;
    let mut loop_depth = 0usize;
    let mut raw_close_marker: Option<&'static str> = None;
    let mut file_value_hits = 0usize;

    for (idx, line) in runtime_lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if let Some(close) = raw_close_marker {
            if trimmed.contains(close) {
                raw_close_marker = None;
            }
            continue;
        }
        if let Some((open, close)) = detect_multiline_raw_open(trimmed)
            && let Some(after_open) = trimmed.split_once(open).map(|(_, rest)| rest)
            && !after_open.contains(close)
        {
            raw_close_marker = Some(close);
            continue;
        }
        if is_non_code_line(trimmed) {
            continue;
        }

        let code_only = strip_quoted_and_comments(line);
        let line_num = idx + 1;

        if code_only.starts_with("for ")
            || code_only.starts_with("while ")
            || code_only.contains(" for ")
            || code_only.contains(" while ")
        {
            loop_depth = loop_depth.saturating_add(1);
        }

        // 1. Runtime .unwrap() / .expect()
        if (code_only.contains(".unwrap()") || code_only.contains(".expect("))
            && !code_only.contains("Static")
        {
            metrics.unwrap_expect_count += 1;
            if !reported_unwrap {
                findings.push(AntiSlopFinding {
                    severity: "CRITICAL".to_string(),
                    category: "unwrap_expect".to_string(),
                    file: file_display.to_string(),
                    line: line_num,
                    title: "Runtime .unwrap() or .expect() in non-test code".to_string(),
                    impact: "Panics on unexpected input or upstream payloads abort worker tasks or the whole process (when panic=abort)".to_string(),
                    recommendation: "Propagate errors via ? / Result, or use safe Option combinators (.get(), .unwrap_or_else())".to_string(),
                });
                reported_unwrap = true;
            }
        }

        // 2. Runtime panic!() workarounds
        if !is_cli_or_mcp_infra
            && code_only.contains("panic!(")
            && !code_only.contains("static_selector")
        {
            metrics.panic_macro_count += 1;
            if !reported_panic {
                findings.push(AntiSlopFinding {
                    severity: "HIGH".to_string(),
                    category: "panic_macro".to_string(),
                    file: file_display.to_string(),
                    line: line_num,
                    title: "Runtime panic!() bypasses zero-panic enforcement".to_string(),
                    impact: "Using match ... { Err => panic!() } in LazyLock or handlers crashes Tokio workers just like .unwrap()".to_string(),
                    recommendation: "Use fallible static_regex/static_selector (Option<T>) verified in #[cfg(test)] or compile-time lazy_regex!(), and enforce deny(clippy::panic)".to_string(),
                });
                reported_panic = true;
            }
        }

        // 3. Undocumented unsafe { ... }
        if code_only.contains("unsafe {") {
            let prev = window_lines(runtime_lines, idx.saturating_sub(3), idx);
            let has_safety = prev.iter().any(|l| {
                let lower = l.to_ascii_lowercase();
                lower.contains("// safety:") || lower.contains("/// # safety")
            });
            if !has_safety {
                metrics.undocumented_unsafe_count += 1;
                if !reported_unsafe {
                    findings.push(AntiSlopFinding {
                        severity: "HIGH".to_string(),
                        category: "undocumented_unsafe".to_string(),
                        file: file_display.to_string(),
                        line: line_num,
                        title: "Undocumented unsafe block missing // SAFETY: invariant".to_string(),
                        impact: "Undocumented unsafe violates Anti-Slop FFI accountability and fails clippy::undocumented_unsafe_blocks".to_string(),
                        recommendation: "Add an explicit '// SAFETY: ...' comment above the unsafe block explaining all upheld invariants".to_string(),
                    });
                    reported_unsafe = true;
                }
            }
        }

        // 4. Unchecked dynamic slice indexing
        if !is_cli_or_mcp_infra && has_unchecked_slice_token(&code_only) {
            metrics.unchecked_indexing_count += 1;
            if !reported_slice {
                findings.push(AntiSlopFinding {
                    severity: "MEDIUM".to_string(),
                    category: "unchecked_indexing".to_string(),
                    file: file_display.to_string(),
                    line: line_num,
                    title: "Unchecked string slice indexing on dynamic payload".to_string(),
                    impact: "Direct &s[a..b] or slice[i] indexing panics on out-of-bounds or mid-UTF-8 byte boundaries and fails clippy::indexing_slicing".to_string(),
                    recommendation: "Use .get(start..end), .split_once(), or slice_utf8_clamped() with floor_char_boundary/ceil_char_boundary".to_string(),
                });
                reported_slice = true;
            }
        }

        // 5. Hot-loop .clone() spam (non-Arc::clone)
        if loop_depth > 0
            && !is_cli_or_mcp_infra
            && code_only.contains(".clone()")
            && !code_only.contains("Arc::clone")
        {
            metrics.hot_clone_count += 1;
            if !reported_loop_clone {
                findings.push(AntiSlopFinding {
                    severity: "MEDIUM".to_string(),
                    category: "hot_loop_clone".to_string(),
                    file: file_display.to_string(),
                    line: line_num,
                    title: "Repeated .clone() inside hot loop".to_string(),
                    impact: "Cloning owned Strings/Vecs in iteration multiplies heap allocator churn instead of borrowing (&T) or moving (into_iter)".to_string(),
                    recommendation: "Borrow &[u8]/&str, consume owned items with into_iter(), or use Arc::clone(&handle) when sharing ref-counted state".to_string(),
                });
                reported_loop_clone = true;
            }
        }

        // 6. Silent error swallowing (`let _ =` without rationale or ad-hoc `eprintln!`)
        if !is_cli_or_mcp_infra && code_only.contains("eprintln!(") {
            metrics.silent_error_swallow_count += 1;
            if !reported_eprintln {
                findings.push(AntiSlopFinding {
                    severity: "MEDIUM".to_string(),
                    category: "adhoc_eprintln".to_string(),
                    file: file_display.to_string(),
                    line: line_num,
                    title: "Ad-hoc eprintln! in runtime service path".to_string(),
                    impact: "Writing unstructured stderr directly bypasses log levels and secret sanitization".to_string(),
                    recommendation: "Propagate Result/AppError via ? and emit structured logs via tracing after masking credentials".to_string(),
                });
                reported_eprintln = true;
            }
        } else if !is_cli_or_mcp_infra && code_only.starts_with("let _ =") {
            let prev = window_lines(runtime_lines, idx.saturating_sub(1), idx);
            let documented = prev
                .iter()
                .any(|l| l.trim_start().starts_with("//") || l.contains("Best-effort"));
            let trivial_ok =
                code_only.contains("set_password") || code_only.contains("remove_file");
            if !documented && !trivial_ok {
                metrics.silent_error_swallow_count += 1;
                if !reported_let_discard {
                    findings.push(AntiSlopFinding {
                        severity: "MEDIUM".to_string(),
                        category: "silent_error_swallow".to_string(),
                        file: file_display.to_string(),
                        line: line_num,
                        title: "Silent error/Result discard via `let _ =`".to_string(),
                        impact: "Discarding fallible Results hides write/network/lock failures in production".to_string(),
                        recommendation: "Propagate via ? or log via tracing; if intentionally best-effort, document why above the line".to_string(),
                    });
                    reported_let_discard = true;
                }
            }
        }

        // Track loop closure crudely when line ends block
        if loop_depth > 0 && trimmed == "}" {
            loop_depth = loop_depth.saturating_sub(1);
        }

        // 7. Count type-erasure tokens
        if !is_cli_or_mcp_infra
            && (code_only.contains("serde_json::Value")
                || code_only.contains("serde_json::json!")
                || code_only.contains("Box<dyn Any>"))
        {
            file_value_hits += 1;
        }
    }

    if file_value_hits > 0 {
        metrics.value_erasure_count += file_value_hits;
        if file_value_hits >= 4 {
            findings.push(AntiSlopFinding {
                severity: "MEDIUM".to_string(),
                category: "type_erasure".to_string(),
                file: file_display.to_string(),
                line: 1,
                title: "Excessive serde_json::Value / json!() type erasure".to_string(),
                impact: "Treating Value/json!() like TS `any` moves schema bugs to runtime and bloats JSON tree heap allocations".to_string(),
                recommendation: "Model known schemas with typed structs, #[serde(untagged)] enums (StringOrNum), or Serde SeqOrMapVisitor".to_string(),
            });
        }
    }

    (is_crate_root, has_full_lock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_comprehensive_rust_slop() {
        let sloppy = r#"
            #![deny(clippy::unwrap_used, clippy::expect_used)]
            static RE: LazyLock<Regex> = LazyLock::new(|| match Regex::new("x") {
                Ok(r) => r,
                Err(e) => panic!("invalid: {e}"),
            });
            pub fn handler(html: &str, items: Vec<String>) -> serde_json::Value {
                let s = &html[..10];
                unsafe { libc::malloc_trim(0); }
                let _ = items.len();
                for item in &items {
                    let _copy = item.clone();
                }
                let v1: serde_json::Value = serde_json::json!({"a": s});
                let v2: serde_json::Value = serde_json::json!({"b": 1});
                let v3: serde_json::Value = serde_json::json!({"c": 2});
                eprintln!("oops");
                let x = items.first().unwrap();
                serde_json::json!({"x": x, "v1": v1, "v2": v2, "v3": v3})
            }
        "#;

        let report = detect_anti_slop(None, Some(sloppy));
        assert_eq!(report.grade, "SLOP_DETECTED");
        assert!(report.metrics.unwrap_expect_count >= 1);
        assert!(report.metrics.panic_macro_count >= 1);
        assert!(report.metrics.undocumented_unsafe_count >= 1);
        assert!(report.metrics.unchecked_indexing_count >= 1);
        assert!(report.metrics.hot_clone_count >= 1);
        assert!(report.metrics.value_erasure_count >= 4);
        assert!(report.metrics.silent_error_swallow_count >= 1);
    }

    #[test]
    fn test_clean_anti_slop_code_passes() {
        let clean = r#"
            #![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing))]
            static RE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("x").ok());
            pub fn handler(html: &str, items: Vec<String>) -> Vec<String> {
                let _slice = html.get(..10).unwrap_or(html);
                // SAFETY: `malloc_trim(0)` is thread-safe in glibc.
                let _ = tokio::task::spawn_blocking(|| unsafe { libc::malloc_trim(0); });
                items.into_iter().collect()
            }
        "#;

        let report = detect_anti_slop(None, Some(clean));
        assert_eq!(report.grade, "CLEAN");
        assert_eq!(report.anti_slop_score, 100);
        assert!(report.findings.is_empty(), "got: {:?}", report.findings);
    }

    #[test]
    fn test_ignores_nested_raw_string_templates() {
        let with_nested_template = r####"
            pub fn build_doc() -> &'static str {
                r##"
                let html = r#"<div>ok</div>"#;
                let res = parse(html).expect("inside doc template");
                "##
            }
        "####;

        let report = detect_anti_slop(None, Some(with_nested_template));
        assert_eq!(report.grade, "CLEAN");
        assert_eq!(report.metrics.unwrap_expect_count, 0);
    }
}
