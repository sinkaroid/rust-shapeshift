use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancellationHazard {
    pub file: String,
    pub line_number: usize,
    pub hazard_type: String,
    pub severity: String,
    pub snippet: String,
    pub description: String,
    pub safe_alternative: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CancellationSafetyReport {
    pub target: String,
    pub total_select_blocks_found: usize,
    pub total_hazards_detected: usize,
    pub is_cancellation_safe: bool,
    pub hazards: Vec<CancellationHazard>,
    pub recommended_architecture: String,
}

const HAZARD_RULES: &[(&str, &str, &str, &str, &str)] = &[
    (
        "read_exact",
        "Partial Frame Desynchronization",
        "FATAL",
        "AsyncReadExt::read_exact is NOT cancellation-safe. If select! drops the future mid-read, bytes already read are lost and the socket stream is permanently desynchronized.",
        "Use a persistent framing buffer with tokio_util::codec::Decoder or pin the read future outside the select! loop.",
    ),
    (
        "read_to_end",
        "Partial Buffer Loss",
        "FATAL",
        "AsyncReadExt::read_to_end discards partially read bytes on cancellation.",
        "Buffer reads incrementally into a persistent BytesMut or dedicated frame reader.",
    ),
    (
        "read_to_string",
        "Partial Buffer Loss",
        "FATAL",
        "AsyncReadExt::read_to_string discards partial string content on drop.",
        "Use bounded incremental line reading or tokio_util::codec::LinesCodec.",
    ),
    (
        "write_all",
        "Partial Frame Corruption",
        "FATAL",
        "AsyncWriteExt::write_all does not guarantee atomic writes across cancellation. Partial frames will corrupt peer protocol state.",
        "Buffer writes into an in-memory queue or spawn a dedicated single-writer task.",
    ),
    (
        ".lock().await",
        "Lock Contention Across Drop",
        "WARNING",
        "Acquiring async Mutex inside select! branch risks aborted critical sections or starvation.",
        "Acquire lock outside the select! or structure state updates as message-passing actors.",
    ),
    (
        "send(",
        "Channel Transit Hazard",
        "WARNING",
        "Bounded mpsc send() inside select! may be dropped while waiting for capacity, leaving caller logic uncertain.",
        "Use reserve().await followed by send() or verify if task decoupling via JoinSet is preferred.",
    ),
];

pub fn check_cancellation_safety(
    file_path: Option<&str>,
    code_snippet: Option<&str>,
) -> CancellationSafetyReport {
    let mut hazards = Vec::new();
    let mut select_blocks = 0;
    let target = file_path
        .unwrap_or(if code_snippet.is_some() {
            "<inline_code>"
        } else {
            "src"
        })
        .to_string();

    if let Some(code) = code_snippet {
        analyze_cancellation_code("<inline_code>", code, &mut select_blocks, &mut hazards);
    } else {
        let p = Path::new(&target);
        if p.is_file() {
            if let Ok(content) = fs::read_to_string(p) {
                analyze_cancellation_code(
                    p.to_str().unwrap_or("file"),
                    &content,
                    &mut select_blocks,
                    &mut hazards,
                );
            }
        } else if p.is_dir() {
            scan_dir_cancellation(p, &mut select_blocks, &mut hazards);
        }
    }

    let is_safe = hazards.is_empty();
    let recommended_arch = if is_safe {
        "EXEMPLARY: No drop-unsafe operations detected inside async cancellation branches."
            .to_string()
    } else {
        r#"RECOMMENDED REFACTORING ARCHITECTURE:
1. Pinned Read Loop Pattern:
   tokio::pin! {
       let read_op = stream.read_buf(&mut buffer);
   }
   tokio::select! {
       res = &mut read_op => { /* advance state */ }
       _ = cancel_rx.changed() => { return; }
   }

2. Frame-Based Decoupling:
   Split I/O into dedicated reader and writer tasks via tokio::spawn, communicating via unbounded or adequately buffered tokio::sync::mpsc channels."#.to_string()
    };

    CancellationSafetyReport {
        target,
        total_select_blocks_found: select_blocks,
        total_hazards_detected: hazards.len(),
        is_cancellation_safe: is_safe,
        hazards,
        recommended_architecture: recommended_arch,
    }
}

fn scan_dir_cancellation(
    dir: &Path,
    select_blocks: &mut usize,
    hazards: &mut Vec<CancellationHazard>,
) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan_dir_cancellation(&path, select_blocks, hazards);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && let Ok(content) = fs::read_to_string(&path)
            {
                analyze_cancellation_code(
                    path.to_str().unwrap_or("file"),
                    &content,
                    select_blocks,
                    hazards,
                );
            }
        }
    }
}

fn analyze_cancellation_code(
    file_path: &str,
    content: &str,
    select_count: &mut usize,
    hazards: &mut Vec<CancellationHazard>,
) {
    let mut in_select = false;
    let mut brace_depth: i32 = 0;

    for (line_idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();

        if trimmed.contains("tokio::select!") || trimmed.contains("select!") {
            in_select = true;
            *select_count += 1;
        }

        if in_select {
            let code_part = strip_comments_and_strings(line);
            brace_depth += code_part.matches('{').count() as i32;
            brace_depth -= code_part.matches('}').count() as i32;

            if !trimmed.starts_with("//") {
                for &(needle, hazard_type, severity, desc, alt) in HAZARD_RULES {
                    if trimmed.contains(needle) {
                        hazards.push(CancellationHazard {
                            file: file_path.to_string(),
                            line_number: line_idx + 1,
                            hazard_type: hazard_type.to_string(),
                            severity: severity.to_string(),
                            snippet: trimmed.to_string(),
                            description: desc.to_string(),
                            safe_alternative: alt.to_string(),
                        });
                    }
                }
            }

            if brace_depth <= 0 && (code_part.contains('}') || !trimmed.contains("select!")) {
                in_select = false;
                brace_depth = 0;
            }
        }
    }
}

fn strip_comments_and_strings(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_str = false;
    let mut prev_escape = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if !in_str && c == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if c == '"' && !prev_escape {
            in_str = !in_str;
            continue;
        }
        prev_escape = c == '\\' && !prev_escape;
        if !in_str {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_read_exact_in_select() {
        let code = r#"
            async fn handle_conn(mut stream: TcpStream) {
                let mut buf = [0u8; 10];
                tokio::select! {
                    res = stream.read_exact(&mut buf) => {
                        println!("Read: {:?}", res);
                    }
                    _ = timeout => {}
                }
            }
        "#;
        let report = check_cancellation_safety(None, Some(code));
        assert_eq!(report.total_select_blocks_found, 1);
        assert!(!report.is_cancellation_safe);
        assert_eq!(report.total_hazards_detected, 1);
        assert_eq!(report.hazards[0].severity, "FATAL");
        assert!(report.hazards[0].snippet.contains("read_exact"));
    }

    #[test]
    fn test_cancellation_safe_code() {
        let code = r#"
            async fn safe_loop() {
                tokio::select! {
                    msg = rx.recv() => {
                        handle(msg);
                    }
                    _ = cancel.notified() => {}
                }
            }
        "#;
        let report = check_cancellation_safety(None, Some(code));
        assert!(report.is_cancellation_safe);
        assert_eq!(report.total_hazards_detected, 0);
    }
}
