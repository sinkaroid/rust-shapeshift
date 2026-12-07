use crate::mcp::tools::anti_slop::{self, AntiSlopFinding, AntiSlopMetrics, window_lines};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Serialize, Deserialize)]
pub struct AuditIssue {
    pub severity: String,
    pub file: String,
    pub title: String,
    pub impact: String,
    pub recommendation: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AuditReport {
    pub score: u32,
    pub scanned_path: String,
    pub total_issues: usize,
    pub critical: usize,
    pub warnings: usize,
    pub issues: Vec<AuditIssue>,
    pub context_guidance: Vec<String>,
    pub summary: String,
}

pub fn run_audit(target_dir: &str) -> AuditReport {
    let path = Path::new(target_dir);
    let mut issues = Vec::new();

    // 1. Audit Cargo.toml
    let cargo_path = path.join("Cargo.toml");
    if cargo_path.exists() {
        if let Ok(content) = fs::read_to_string(&cargo_path) {
            if !content.contains("panic = \"abort\"") {
                issues.push(AuditIssue {
                    severity: "CRITICAL".to_string(),
                    file: "Cargo.toml".to_string(),
                    title: "Missing panic = 'abort' in release profile".to_string(),
                    impact: "Unwinding on panics bloats binary size by ~20-30% and keeps worker thread allocations in limbo".to_string(),
                    recommendation: "Add 'panic = \"abort\"' under [profile.release]".to_string(),
                });
            }
            if !content.contains("lto =") {
                issues.push(AuditIssue {
                    severity: "HIGH".to_string(),
                    file: "Cargo.toml".to_string(),
                    title: "Link-Time Optimization (LTO) disabled".to_string(),
                    impact: "Inhibits cross-crate inlining, monomorphized dead code elimination, and auto-vectorization".to_string(),
                    recommendation: "Set 'lto = \"thin\"' (fast compile) or 'lto = \"fat\"' (smallest binary) under [profile.release]".to_string(),
                });
            }
            if !content.contains("codegen-units = 1") {
                issues.push(AuditIssue {
                    severity: "MEDIUM".to_string(),
                    file: "Cargo.toml".to_string(),
                    title: "Multiple codegen-units in release".to_string(),
                    impact: "Parallel compilation limits global compiler optimizations and prevents aggressive inlining".to_string(),
                    recommendation: "Set 'codegen-units = 1' under [profile.release]".to_string(),
                });
            }
        }
    } else {
        issues.push(AuditIssue {
            severity: "INFO".to_string(),
            file: "Cargo.toml".to_string(),
            title: "No Cargo.toml found in target directory".to_string(),
            impact: "Cannot verify release profile optimizations".to_string(),
            recommendation: "Ensure audit is executed from the Rust workspace root".to_string(),
        });
    }

    // 2. Audit Dockerfile
    let docker_path = path.join("Dockerfile");
    if let Ok(content) = fs::read_to_string(&docker_path) {
        if content.contains("ENV TOKIO_WORKER_THREADS")
            || content.contains("ENV MALLOC_MMAP_THRESHOLD_")
            || content.contains("ENV MALLOC_TRIM_THRESHOLD_")
        {
            issues.push(AuditIssue {
                severity: "HIGH".to_string(),
                file: "Dockerfile".to_string(),
                title: "Hardcoded Tokio/glibc tuning overrides in Dockerfile".to_string(),
                impact: "Hardcoding TOKIO_WORKER_THREADS or low MALLOC_MMAP_THRESHOLD_ in Dockerfile throttles multi-core throughput and forces repeated mmap/munmap syscalls on HTML/JSON buffers".to_string(),
                recommendation: "Verify workload scope with the user first: for public OSS repos or multi-core/high-latency-SLA APIs, remove hardcoded Dockerfile overrides so native defaults apply; for private/tight-RSS containers, move them to opt-in 'docker run -e' flags".to_string(),
            });
        }
        if content.contains("FROM rust:") && !content.to_ascii_lowercase().contains("as builder") {
            issues.push(AuditIssue {
                severity: "HIGH".to_string(),
                file: "Dockerfile".to_string(),
                title: "Single-stage build detected".to_string(),
                impact: "Leaves cargo, rustc, and compile tools in production image, inflating image size beyond 1GB".to_string(),
                recommendation: "Adopt sub-80MB multi-stage build: builder -> debian:bookworm-slim".to_string(),
            });
        }
    }

    // 3. Scan Rust source files in src/
    let src_dir = path.join("src");
    if src_dir.exists() {
        scan_source_dir(&src_dir, &mut issues);
    }

    let critical = issues.iter().filter(|i| i.severity == "CRITICAL").count();
    let warnings = issues
        .iter()
        .filter(|i| i.severity == "HIGH" || i.severity == "MEDIUM")
        .count();

    let penalty = (critical * 25) + (warnings * 10);
    let score = if penalty >= 100 {
        10
    } else {
        100 - penalty as u32
    };

    let summary = if critical == 0 && warnings == 0 {
        "Excellent! No critical memory or runtime anti-patterns detected.".to_string()
    } else {
        format!(
            "Audited with {} critical and {} warning issues. Optimization score: {}/100.",
            critical, warnings, score
        )
    };

    let context_guidance = vec![
        "Confirm repository scope (public OSS/published image vs private single-tenant) and SLA priority (p99 latency vs RSS ceiling) with the user before mutating code or Dockerfiles.".to_string(),
        "Keep runtime/allocator overrides (TOKIO_WORKER_THREADS, MALLOC_*, MALLOC_TRIM, DISABLE_THP, CACHE_COMPRESS) opt-in unless explicitly scoped for a private constrained container.".to_string(),
    ];

    AuditReport {
        score,
        scanned_path: target_dir.to_string(),
        total_issues: issues.len(),
        critical,
        warnings,
        issues,
        context_guidance,
        summary,
    }
}

fn scan_source_dir(dir: &Path, issues: &mut Vec<AuditIssue>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                scan_source_dir(&entry_path, issues);
            } else if entry_path.extension().and_then(|s| s.to_str()) == Some("rs") {
                scan_file(&entry_path, issues);
            }
        }
    }
}

fn scan_file(file: &Path, issues: &mut Vec<AuditIssue>) {
    let file_display = file.display().to_string();

    if let Ok(content) = fs::read_to_string(file) {
        let lines: Vec<&str> = content.lines().collect();
        let runtime_end = anti_slop::runtime_end_index(&lines);
        let runtime_lines = window_lines(&lines, 0, runtime_end);
        let code_lines = anti_slop::extract_code_lines(runtime_lines);

        // Anti-pattern: std::sync::Mutex across .await in runtime code
        let has_sync_mutex = code_lines.iter().any(|l| l.contains("std::sync::Mutex"));
        let has_await = code_lines.iter().any(|l| l.contains(".await"));
        if has_sync_mutex && has_await {
            issues.push(AuditIssue {
                severity: "CRITICAL".to_string(),
                file: file_display.clone(),
                title: "Potential synchronous lock across .await".to_string(),
                impact: "Holding std::sync::MutexGuard across .await starves the Tokio worker thread pool and causes severe deadlocks".to_string(),
                recommendation: "Scope lock to synchronous block before .await, or use tokio::sync::Mutex, or adopt channel actor".to_string(),
            });
        }

        // Anti-pattern: Per-request or unoffloaded malloc_trim(0) inside async/middleware paths
        let mut pending_async = false;
        let mut async_brace_depth = 0usize;
        let mut middleware_trim = false;
        let mut async_trim = false;
        for (idx, code_only) in code_lines.iter().enumerate() {
            let (in_async_fn, close_braces) =
                anti_slop::begin_async_line(code_only, &mut pending_async, &mut async_brace_depth);
            if !code_only.trim_start().is_empty()
                && (code_only.contains("malloc_trim(") || code_only.contains("trim_memory()"))
            {
                let start = idx.saturating_sub(25);
                let nearby = code_lines
                    .get(start..(idx + 25).min(code_lines.len()))
                    .unwrap_or(&[]);
                let near_middleware = nearby.iter().any(|l| {
                    l.contains("next.run(")
                        || l.contains("ServiceRequest")
                        || l.contains("Middleware")
                });
                let near_spawn_blocking = code_lines
                    .get(idx.saturating_sub(5)..(idx + 5).min(code_lines.len()))
                    .unwrap_or(&[])
                    .iter()
                    .any(|l| l.contains("spawn_blocking"));

                if near_middleware && !near_spawn_blocking {
                    middleware_trim = true;
                    break;
                } else if in_async_fn && !near_spawn_blocking {
                    async_trim = true;
                }
            }
            anti_slop::end_async_line(&mut async_brace_depth, close_braces);
        }
        if middleware_trim {
            issues.push(AuditIssue {
                severity: "CRITICAL".to_string(),
                file: file_display.clone(),
                title: "Per-request malloc_trim() inside HTTP middleware".to_string(),
                impact: "Calling malloc_trim(0) on every HTTP request locks glibc heap arenas and triggers constant page re-faults under concurrency".to_string(),
                recommendation: "Remove trim_memory() from request middleware; only run periodic trimming opt-in (MALLOC_TRIM=true) via tokio::task::spawn_blocking".to_string(),
            });
        } else if async_trim {
            issues.push(AuditIssue {
                severity: "HIGH".to_string(),
                file: file_display.clone(),
                title: "Unoffloaded synchronous malloc_trim() on async worker".to_string(),
                impact: "Running libc::malloc_trim(0) directly in an async task locks arenas on a Tokio reactor worker thread".to_string(),
                recommendation: "Gate behind opt-in env flag (e.g. MALLOC_TRIM=true) and offload to tokio::task::spawn_blocking".to_string(),
            });
        }

        // Anti-pattern: Hardcoded Tokio worker_threads fallback when env var is unset
        let mut hardcoded_worker_threads = false;
        for (idx, line) in runtime_lines.iter().enumerate() {
            if line.contains("TOKIO_WORKER_THREADS")
                && !anti_slop::is_non_code_line(line.trim_start())
            {
                let code_win = code_lines
                    .get(idx..(idx + 12).min(code_lines.len()))
                    .unwrap_or(&[]);
                let has_unwrap_or = code_win
                    .iter()
                    .any(|l| l.contains(".unwrap_or(") || l.contains(".unwrap_or_else("));
                let has_threads_or_clamp = code_win
                    .iter()
                    .any(|l| l.contains("worker_threads") || l.contains(".clamp("));
                if has_unwrap_or && has_threads_or_clamp {
                    hardcoded_worker_threads = true;
                    break;
                }
            }
        }
        if hardcoded_worker_threads {
            issues.push(AuditIssue {
                severity: "HIGH".to_string(),
                file: file_display.clone(),
                title: "Hardcoded worker_threads fallback overrides native Tokio parallelism".to_string(),
                impact: "Using .unwrap_or(2) or .clamp() when TOKIO_WORKER_THREADS is unset throttles multi-core servers".to_string(),
                recommendation: "Only call .worker_threads(n) when TOKIO_WORKER_THREADS is explicitly set; otherwise preserve Tokio's native available_parallelism()".to_string(),
            });
        }

        // Anti-pattern: Restrictive reqwest pool_max_idle_per_host cap (only flag small caps <= 16)
        let mut small_pool_cap: Option<String> = None;
        for code_line in &code_lines {
            if let Some(pos) = code_line.find("pool_max_idle_per_host(")
                && let Some(after) = code_line.get(pos + "pool_max_idle_per_host(".len()..)
            {
                let num_str: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '_')
                    .filter(|c| *c != '_')
                    .collect();
                if num_str.parse::<usize>().is_ok_and(|n| n <= 16) {
                    small_pool_cap = Some(num_str);
                    break;
                }
            }
        }
        if let Some(num_str) = small_pool_cap {
            issues.push(AuditIssue {
                severity: "MEDIUM".to_string(),
                file: file_display.clone(),
                title: format!("Restrictive pool_max_idle_per_host({num_str}) cap may cause handshake churn"),
                impact: "Capping idle connections per host to a small number forces repeated TCP+TLS handshakes under burst concurrency".to_string(),
                recommendation: "Prefer reqwest's default unlimited idle pool unless host FD limits specifically require a cap".to_string(),
            });
        }

        // Anti-pattern: Unconditional PR_SET_THP_DISABLE without opt-in env guard
        if code_lines.iter().any(|l| l.contains("PR_SET_THP_DISABLE"))
            && !content.contains("DISABLE_THP")
            && !code_lines.iter().any(|l| l.contains("env::var"))
        {
            issues.push(AuditIssue {
                severity: "MEDIUM".to_string(),
                file: file_display.clone(),
                title: "Unconditional PR_SET_THP_DISABLE overrides host kernel memory policy".to_string(),
                impact: "Forcing THP off unconditionally prevents larger page mappings even on high-memory dedicated servers".to_string(),
                recommendation: "Gate PR_SET_THP_DISABLE behind an opt-in flag (e.g. DISABLE_THP=true, default false)".to_string(),
            });
        }

        // Anti-pattern: Synchronous compression (flate2/zstd) inside async fn without spawn_blocking
        let mut sync_compression_in_async = false;
        for (idx, code_line) in code_lines.iter().enumerate() {
            if code_line.contains("async fn ") {
                let body_win = code_lines
                    .get(idx..(idx + 60).min(code_lines.len()))
                    .unwrap_or(&[])
                    .join("\n");
                let has_sync_compress = body_win.contains("GzEncoder")
                    || body_win.contains("GzDecoder")
                    || body_win.contains("zstd::encode_all")
                    || body_win.contains("zstd::decode_all");
                if has_sync_compress && !body_win.contains("spawn_blocking") {
                    sync_compression_in_async = true;
                    break;
                }
            }
        }
        if sync_compression_in_async {
            issues.push(AuditIssue {
                severity: "HIGH".to_string(),
                file: file_display.clone(),
                title: "Synchronous compression/decompression inside async fn".to_string(),
                impact: "Running flate2/zstd directly on Tokio worker threads stalls the async I/O reactor and degrades tail latency".to_string(),
                recommendation: "Keep payload compression opt-in (CACHE_COMPRESS=false by default) and offload payloads >16 KiB via tokio::task::spawn_blocking".to_string(),
            });
        }

        // Anti-pattern: Unpruned DOM parsing or unguarded double-parse fallback
        let has_zero_dom_fastpath =
            content.contains("extract_") || content.contains("serde_json::from_slice");
        let uses_parse_document = code_lines
            .iter()
            .any(|l| l.contains("Html::parse_document"));
        if uses_parse_document
            && !content.contains("..")
            && !content.contains("slice")
            && !content.contains("prune")
            && !has_zero_dom_fastpath
        {
            issues.push(AuditIssue {
                severity: "HIGH".to_string(),
                file: file_display.clone(),
                title: "Full DOM tree parse on raw HTML".to_string(),
                impact: "Parsing full documents into DOM AST creates thousands of heap nodes. Consumes 20-50MB RAM per request".to_string(),
                recommendation: "Prefer Zero-DOM raw slice extraction or pre-parse slicing (html.get(..end_pos)) before calling parse_document".to_string(),
            });
        } else if uses_parse_document
            && code_lines.iter().any(|l| l.contains(".is_empty()"))
            && !content.contains(".len() <")
        {
            issues.push(AuditIssue {
                severity: "MEDIUM".to_string(),
                file: file_display.clone(),
                title: "Potential unguarded DOM double-parse fallback".to_string(),
                impact: "Re-parsing full HTML on empty results without checking `pruned.len() < raw.len()` double-parses 404s and unmarked pages".to_string(),
                recommendation: "Guard fallback parse with `if items.is_empty() && pruned.len() < html_str.len()`".to_string(),
            });
        }

        // Anti-pattern: Regex compilation inside functions
        if code_lines.iter().any(|l| l.contains("Regex::new"))
            && !code_lines
                .iter()
                .any(|l| l.contains("LazyLock") || l.contains("lazy_static"))
        {
            issues.push(AuditIssue {
                severity: "MEDIUM".to_string(),
                file: file_display.clone(),
                title: "Dynamic regex compilation in hot path".to_string(),
                impact: "Compiling regex AST repeatedly wastes CPU cycles and generates heap churn".to_string(),
                recommendation: "Use 'static RE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(...).ok())' (or lazy_regex!) verified in tests".to_string(),
            });
        }

        let runtime_end = anti_slop::runtime_end_index(&lines);
        let runtime_lines = window_lines(&lines, 0, runtime_end);
        let mut anti_findings: Vec<AntiSlopFinding> = Vec::new();
        let mut anti_metrics = AntiSlopMetrics::default();
        anti_slop::scan_runtime_anti_slop(
            &file_display,
            runtime_lines,
            &mut anti_findings,
            &mut anti_metrics,
        );
        for f in anti_findings {
            issues.push(AuditIssue {
                severity: f.severity,
                file: f.file,
                title: f.title,
                impact: f.impact,
                recommendation: f.recommendation,
            });
        }

        // Anti-pattern: Disconnected synthetic DOM placeholders in tests (scan test section only, skipping detector self-tests)
        let test_section = window_lines(&lines, runtime_end, lines.len()).join("\n");
        let is_test_context =
            !test_section.is_empty() && !test_section.contains("verify_test_fixtures(");
        if is_test_context {
            let has_synthetic_placeholder = test_section.contains("class=\\\"item\\\"")
                || test_section.contains("class=\"item\"")
                || test_section.contains("class=\\\"main-content\\\"")
                || test_section.contains("class=\"main-content\"")
                || test_section.contains("Card 1")
                || test_section.contains("Card 2")
                || (test_section.contains("mock_search_html") && !test_section.contains("real_"));
            if has_synthetic_placeholder {
                issues.push(AuditIssue {
                    severity: "HIGH".to_string(),
                    file: file_display,
                    title: "Disconnected synthetic DOM mock in tests".to_string(),
                    impact: "Tests pass against synthetic placeholders (e.g. .item, .main-content) that do not exist on live target sites, masking production breakages".to_string(),
                    recommendation: "Enforce Law of Real DOM Fixtures: use compact inline real production DOM snippets with dual assertions (see real_world_testing_and_dom_fixtures.md)".to_string(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_detects_regression_patterns() {
        let mut issues = Vec::new();
        let bad_code = r#"
            pub async fn telemetry_middleware(req: Request<Body>, next: Next) -> Response {
                let res = next.run(req).await;
                crate::util::trim_memory();
                res
            }
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(env::var("TOKIO_WORKER_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2));
        "#;
        let tmp = std::env::temp_dir().join("rust_shapeshift_audit_test.rs");
        let _ = fs::write(&tmp, bad_code);
        scan_file(&tmp, &mut issues);
        let _ = fs::remove_file(&tmp);

        assert!(
            issues
                .iter()
                .any(|i| i.title.contains("Per-request malloc_trim"))
        );
        assert!(
            issues
                .iter()
                .any(|i| i.title.contains("Hardcoded worker_threads fallback"))
        );
    }

    #[test]
    fn test_scan_allows_opt_in_offloaded_patterns() {
        let mut issues = Vec::new();
        let good_code = r#"
            let disable_thp = std::env::var("DISABLE_THP").map(|v| v == "true").unwrap_or(false);
            let mut builder = tokio::runtime::Builder::new_multi_thread();
            if let Some(n) = std::env::var("TOKIO_WORKER_THREADS").ok().and_then(|v| v.parse::<usize>().ok()) {
                builder.worker_threads(n);
            }
            if malloc_trim {
                // SAFETY: `malloc_trim(0)` is thread-safe in glibc.
                let _ = tokio::task::spawn_blocking(|| unsafe { libc::malloc_trim(0); }).await;
            }
        "#;
        let tmp = std::env::temp_dir().join("rust_shapeshift_audit_clean_test.rs");
        let _ = fs::write(&tmp, good_code);
        scan_file(&tmp, &mut issues);
        let _ = fs::remove_file(&tmp);

        assert!(
            issues.is_empty(),
            "Expected 0 issues for opt-in offloaded patterns, got: {issues:?}"
        );
    }

    #[test]
    fn test_scan_pool_cap_numeric_and_sync_compress_async() {
        let mut issues = Vec::new();
        let code = r#"
            let client = reqwest::Client::builder().pool_max_idle_per_host(100).build();
            async fn get_cached() {
                let mut enc = GzEncoder::new(Vec::new(), Compression::default());
            }
        "#;
        let tmp = std::env::temp_dir().join("rust_shapeshift_audit_pool_compress.rs");
        let _ = fs::write(&tmp, code);
        scan_file(&tmp, &mut issues);
        let _ = fs::remove_file(&tmp);

        assert!(
            !issues
                .iter()
                .any(|i| i.title.contains("pool_max_idle_per_host"))
        );
        assert!(
            issues
                .iter()
                .any(|i| i.title.contains("Synchronous compression"))
        );
    }

    #[test]
    fn test_scan_detects_anti_slop_violations() {
        let mut issues = Vec::new();
        let sloppy_code = r#"
            #![deny(clippy::unwrap_used, clippy::expect_used)]
            static RE: LazyLock<Regex> = LazyLock::new(|| match Regex::new("a") {
                Ok(r) => r,
                Err(e) => panic!("bad regex: {e}"),
            });
            pub async fn run_slop(payload: &str) -> serde_json::Value {
                unsafe { libc::malloc_trim(0); }
                let s = &payload[..10];
                let _v1: serde_json::Value = serde_json::json!({"a": s});
                let _v2: serde_json::Value = serde_json::json!({"b": 2});
                let _v3: serde_json::Value = serde_json::json!({"c": 3});
                eprintln!("debug");
                _v1
            }
        "#;
        let tmp = std::env::temp_dir().join("rust_shapeshift_audit_antislop_test.rs");
        let _ = fs::write(&tmp, sloppy_code);
        scan_file(&tmp, &mut issues);
        let _ = fs::remove_file(&tmp);

        assert!(issues.iter().any(|i| i.title.contains("panic!()")));
        assert!(
            issues
                .iter()
                .any(|i| i.title.contains("Undocumented unsafe"))
        );
        assert!(
            issues
                .iter()
                .any(|i| i.title.contains("Unchecked string slice"))
        );
        assert!(issues.iter().any(|i| i.title.contains("serde_json::Value")));
        assert!(issues.iter().any(|i| i.title.contains("eprintln!")));
    }

    #[test]
    fn test_scan_allows_anti_slop_compliant_code() {
        let mut issues = Vec::new();
        let clean_code = r#"
            #![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing, clippy::string_slice))]
            static RE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("a").ok());
            pub fn run_clean(html: &str) -> &str {
                // SAFETY: `malloc_trim(0)` is thread-safe in glibc.
                let _ = tokio::task::spawn_blocking(|| unsafe { libc::malloc_trim(0); });
                html.get(..10).unwrap_or(html)
            }
        "#;
        let tmp = std::env::temp_dir().join("rust_shapeshift_audit_antislop_clean_lib.rs");
        let _ = fs::write(&tmp, clean_code);
        scan_file(&tmp, &mut issues);
        let _ = fs::remove_file(&tmp);

        assert!(
            issues.is_empty(),
            "Expected 0 issues for anti-slop compliant code, got: {issues:?}"
        );
    }
}
