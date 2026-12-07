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
        clippy::indexing_slicing,
        clippy::string_slice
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum LexState {
    Normal,
    BlockComment(usize),
    DoubleQuote { escaped: bool },
    RawString { hashes: usize },
}

pub(crate) fn extract_code_lines(lines: &[&str]) -> Vec<String> {
    let mut state = LexState::Normal;
    let mut out = Vec::with_capacity(lines.len());

    for line in lines {
        let mut buf = String::with_capacity(line.len());
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut prev_ident = false;

        while i < bytes.len() {
            let b = bytes.get(i).copied().unwrap_or(0);
            match state {
                LexState::DoubleQuote { escaped } => {
                    if escaped {
                        state = LexState::DoubleQuote { escaped: false };
                    } else if b == b'\\' {
                        state = LexState::DoubleQuote { escaped: true };
                    } else if b == b'"' {
                        state = LexState::Normal;
                        prev_ident = false;
                    }
                    i += 1;
                }
                LexState::RawString { hashes } => {
                    if b == b'"' && (1..=hashes).all(|k| bytes.get(i + k) == Some(&b'#')) {
                        state = LexState::Normal;
                        prev_ident = false;
                        i += 1 + hashes;
                    } else {
                        i += 1;
                    }
                }
                LexState::BlockComment(depth) => {
                    if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                        state = LexState::BlockComment(depth + 1);
                        i += 2;
                    } else if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                        state = if depth <= 1 {
                            LexState::Normal
                        } else {
                            LexState::BlockComment(depth - 1)
                        };
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                LexState::Normal => {
                    if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
                        break;
                    }
                    if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                        state = LexState::BlockComment(1);
                        i += 2;
                        continue;
                    }
                    let is_raw_start = (b == b'r' && !prev_ident)
                        || ((b == b'b' || b == b'c')
                            && !prev_ident
                            && bytes.get(i + 1) == Some(&b'r'));
                    if is_raw_start {
                        let r_idx = if b == b'r' { i } else { i + 1 };
                        let mut k = r_idx + 1;
                        while bytes.get(k) == Some(&b'#') {
                            k += 1;
                        }
                        if bytes.get(k) == Some(&b'"') {
                            let hashes = k - (r_idx + 1);
                            state = LexState::RawString { hashes };
                            i = k + 1;
                            continue;
                        }
                    }
                    if b == b'"' {
                        state = LexState::DoubleQuote { escaped: false };
                        i += 1;
                        continue;
                    }
                    if b == b'\'' {
                        if bytes.get(i + 1) == Some(&b'\\') && bytes.get(i + 3) == Some(&b'\'') {
                            i += 4;
                            prev_ident = false;
                            continue;
                        }
                        if let Some(ch_slice) = line.get(i + 1..) {
                            let mut chars = ch_slice.chars();
                            if let Some(first_ch) = chars.next()
                                && first_ch != '\''
                                && first_ch != '\n'
                                && chars.next() == Some('\'')
                            {
                                i += 1 + first_ch.len_utf8() + 1;
                                prev_ident = false;
                                continue;
                            }
                        }
                    }
                    if let Some(ch) = line.get(i..).and_then(|s| s.chars().next()) {
                        buf.push(ch);
                        prev_ident = ch.is_ascii_alphanumeric() || ch == '_';
                        i += ch.len_utf8();
                    } else {
                        i += 1;
                    }
                }
            }
        }
        out.push(buf);
    }
    out
}

fn has_unsafe_block(code_only: &str) -> bool {
    let mut rest = code_only;
    while let Some(pos) = rest.find("unsafe") {
        let before_ok = pos == 0
            || rest
                .get(..pos)
                .and_then(|s| s.chars().next_back())
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
        if let Some(after) = rest.get(pos + "unsafe".len()..) {
            if before_ok && after.trim_start().starts_with('{') {
                return true;
            }
            rest = after;
        } else {
            break;
        }
    }
    false
}

fn has_unchecked_slice_token(code_only: &str) -> bool {
    let mut prev: Option<char> = None;
    let mut chars = code_only.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '['
            && let Some(p) = prev
            && (p.is_ascii_alphanumeric() || p == '_' || p == ')')
            && chars.peek() != Some(&']')
        {
            return true;
        }
        prev = Some(ch);
    }
    false
}

pub(crate) fn begin_async_line(
    code_only: &str,
    pending_async: &mut bool,
    async_brace_depth: &mut usize,
) -> (bool, usize) {
    if *async_brace_depth == 0
        && (code_only.contains("async fn ")
            || code_only.trim_start().starts_with("async fn")
            || code_only.contains("async move")
            || code_only.contains("async {"))
    {
        *pending_async = true;
    }
    let open_braces = code_only.chars().filter(|&c| c == '{').count();
    let close_braces = code_only.chars().filter(|&c| c == '}').count();
    if *pending_async && open_braces > 0 {
        *async_brace_depth = async_brace_depth.saturating_add(open_braces);
        *pending_async = false;
    } else if *pending_async && code_only.contains(';') {
        *pending_async = false;
    } else if *async_brace_depth > 0 {
        *async_brace_depth = async_brace_depth.saturating_add(open_braces);
    }
    (*async_brace_depth > 0, close_braces)
}

pub(crate) fn end_async_line(async_brace_depth: &mut usize, close_braces: usize) {
    if *async_brace_depth > 0 && close_braces > 0 {
        *async_brace_depth = async_brace_depth.saturating_sub(close_braces);
    }
}

/// Scans non-test Rust source lines for Anti-Slop violations and updates aggregate counts.
/// Returns `(is_crate_root, has_full_6_lint_lock)`.
pub(crate) fn scan_runtime_anti_slop(
    file_display: &str,
    runtime_lines: &[&str],
    findings: &mut Vec<AntiSlopFinding>,
    metrics: &mut AntiSlopMetrics,
) -> (bool, bool) {
    let runtime_src = runtime_lines.join("\n");
    let is_crate_root = file_display.ends_with("main.rs") || file_display.ends_with("lib.rs");

    let has_full_lock = runtime_src.contains("clippy::unwrap_used")
        && runtime_src.contains("clippy::expect_used")
        && runtime_src.contains("clippy::panic")
        && runtime_src.contains("clippy::undocumented_unsafe_blocks")
        && runtime_src.contains("clippy::indexing_slicing")
        && runtime_src.contains("clippy::string_slice");

    if is_crate_root && runtime_src.contains("clippy::unwrap_used") && !has_full_lock {
        findings.push(AntiSlopFinding {
            severity: "MEDIUM".to_string(),
            category: "crate_lint_lock".to_string(),
            file: file_display.to_string(),
            line: 1,
            title: "Incomplete crate-root Anti-Slop lint lock".to_string(),
            impact: "Missing any of the 6 crate-root lints (including clippy::indexing_slicing and clippy::string_slice) leaves panicking paths open to slop".to_string(),
            recommendation: "Enforce #![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing, clippy::string_slice))]".to_string(),
        });
    }

    let code_lines = extract_code_lines(runtime_lines);
    let mut reported_unwrap = false;
    let mut reported_panic = false;
    let mut reported_unsafe = false;
    let mut reported_slice = false;
    let mut reported_eprintln = false;
    let mut reported_let_discard = false;
    let mut reported_loop_clone = false;
    let mut loop_depth = 0usize;
    let mut pending_async = false;
    let mut async_brace_depth = 0usize;
    let mut file_value_hits = 0usize;

    for (idx, code_only) in code_lines.iter().enumerate() {
        let raw_line = runtime_lines.get(idx).copied().unwrap_or("");
        let trimmed = raw_line.trim_start();
        let code_trimmed = code_only.trim_start();
        if code_trimmed.is_empty() {
            continue;
        }
        let line_num = idx + 1;

        let (in_async_fn, close_braces) =
            begin_async_line(code_only, &mut pending_async, &mut async_brace_depth);

        if code_trimmed.starts_with("for ")
            || code_trimmed.starts_with("while ")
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
        if code_only.contains("panic!(") {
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
        if has_unsafe_block(code_only) {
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
        if has_unchecked_slice_token(code_only) {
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
        if loop_depth > 0 && code_only.contains(".clone()") && !code_only.contains("Arc::clone") {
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

        // 6. Silent error swallowing (`let _ =` without rationale or ad-hoc `eprintln!` in async handlers)
        if in_async_fn && code_only.contains("eprintln!(") {
            metrics.silent_error_swallow_count += 1;
            if !reported_eprintln {
                findings.push(AntiSlopFinding {
                    severity: "MEDIUM".to_string(),
                    category: "adhoc_eprintln".to_string(),
                    file: file_display.to_string(),
                    line: line_num,
                    title: "Ad-hoc eprintln! inside async runtime handler".to_string(),
                    impact: "Blocking stderr writes inside async tasks stall worker threads and bypass structured log sanitization".to_string(),
                    recommendation: "Propagate Result/AppError via ? and emit structured logs via tracing after masking credentials".to_string(),
                });
                reported_eprintln = true;
            }
        } else if code_trimmed.starts_with("let _ =") {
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

        // Track loop and async-block closures
        if loop_depth > 0 && trimmed == "}" {
            loop_depth = loop_depth.saturating_sub(1);
        }
        end_async_line(&mut async_brace_depth, close_braces);

        // 7. Count type-erasure tokens
        if code_only.contains("serde_json::Value")
            || code_only.contains("serde_json::json!")
            || code_only.contains("Box<dyn Any>")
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
            pub async fn handler(payload: &str, items: Vec<String>) -> serde_json::Value {
                let s = &payload[..10];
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
            #![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing, clippy::string_slice))]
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

    #[test]
    fn test_zero_path_bias_catches_slop_in_mcp_and_bin_files() {
        let slop_lines: Vec<&str> = vec![
            "pub async fn handle(buf: &[u8]) -> serde_json::Value {",
            "    let slice = &buf[..4];",
            "    let _ = slice.len();",
            "    let a = serde_json::json!({\"k\": 1});",
            "    let b = serde_json::json!({\"k\": 2});",
            "    let c = serde_json::json!({\"k\": 3});",
            "    let d = serde_json::json!({\"k\": 4});",
            "    eprintln!(\"async stderr slop\");",
            "    if buf.is_empty() { panic!(\"boom\"); }",
            "    serde_json::json!([a, b, c, d])",
            "}",
        ];

        for path in ["src/mcp/user_handler.rs", "src/bin/worker.rs"] {
            let mut findings = Vec::new();
            let mut metrics = AntiSlopMetrics::default();
            scan_runtime_anti_slop(path, &slop_lines, &mut findings, &mut metrics);
            assert!(metrics.panic_macro_count >= 1, "{path} missed panic!()");
            assert!(
                metrics.unchecked_indexing_count >= 1,
                "{path} missed unchecked slice"
            );
            assert!(
                metrics.value_erasure_count >= 4,
                "{path} missed Value erasure"
            );
            assert!(
                metrics.silent_error_swallow_count >= 2,
                "{path} missed async eprintln! and let _ ="
            );
        }
    }

    #[test]
    fn test_allows_sync_cli_eprintln_without_path_whitelist() {
        let cli_lines: Vec<&str> = vec![
            "pub fn run_cli() {",
            "    eprintln!(\"Usage error: missing argument\");",
            "}",
        ];
        let mut findings = Vec::new();
        let mut metrics = AntiSlopMetrics::default();
        scan_runtime_anti_slop(
            "src/custom_runner.rs",
            &cli_lines,
            &mut findings,
            &mut metrics,
        );
        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
        assert_eq!(metrics.silent_error_swallow_count, 0);
    }

    #[test]
    fn test_multiline_strings_and_ident_unsafe_not_flagged() {
        let clean = r#"
            #![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing, clippy::string_slice))]
            pub fn print_help(is_unsafe: bool) {
                println!("
  [COMMAND] [OPTIONS]
  let _ = nothing;
");
                if !is_unsafe {
                    let quote_char = '"';
                    let _ = quote_char;
                }
            }
        "#;
        let report = detect_anti_slop(None, Some(clean));
        assert_eq!(report.grade, "CLEAN", "findings: {:?}", report.findings);
        assert_eq!(report.metrics.unchecked_indexing_count, 0);
        assert_eq!(report.metrics.undocumented_unsafe_count, 0);
    }
}
