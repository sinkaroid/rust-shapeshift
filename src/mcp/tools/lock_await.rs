use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Serialize, Deserialize)]
pub struct LockAwaitHazard {
    pub location: String,
    pub lock_type: String,
    pub hazard_description: String,
    pub thread_starvation_risk: String,
    pub recommended_fix: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LockAwaitReport {
    pub total_scanned: usize,
    pub hazard_count: usize,
    pub hazards: Vec<LockAwaitHazard>,
    pub risk_summary: String,
    pub suggested_remediation: String,
}

fn scan_text_for_lock_await(content: &str, source_name: &str, hazards: &mut Vec<LockAwaitHazard>) {
    let lines: Vec<&str> = content.lines().collect();

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();

        // Check for synchronous lock acquisitions
        let is_sync_lock = (trimmed.contains(".lock()")
            || trimmed.contains(".lock().unwrap()")
            || trimmed.contains(".read()")
            || trimmed.contains(".write()"))
            && !trimmed.contains(".lock().await") // Not a Tokio async mutex
            && !trimmed.contains(".read().await")
            && !trimmed.contains(".write().await");

        if is_sync_lock {
            let guard_var = trimmed
                .strip_prefix("let ")
                .map(|s| s.trim_start_matches("mut ").trim())
                .and_then(|s| s.split([':', '=', ' ']).next())
                .filter(|s| !s.is_empty());

            // Track brace scope depth from the lock line; if the enclosing block closes
            // or `drop(guard)` occurs before `.await`, the lock is NOT held across `.await`.
            let mut brace_depth: i32 =
                line.matches('{').count() as i32 - line.matches('}').count() as i32;
            let window_end = (idx + 30).min(lines.len());
            for (check_idx, raw_next) in lines.iter().enumerate().take(window_end).skip(idx + 1) {
                let next_line = raw_next.trim();
                brace_depth += next_line.matches('{').count() as i32;
                brace_depth -= next_line.matches('}').count() as i32;

                if brace_depth < 0 {
                    break;
                }
                if let Some(gv) = guard_var
                    && next_line.contains(&format!("drop({gv})"))
                {
                    break;
                }
                if next_line.contains(".await") {
                    let lock_type = if trimmed.contains("parking_lot") {
                        "parking_lot::MutexGuard / RwLockGuard (Send but blocks Tokio worker)"
                            .to_string()
                    } else {
                        "std::sync::MutexGuard / RwLockGuard (!Send across await)".to_string()
                    };

                    hazards.push(LockAwaitHazard {
                        location: format!("{source_name}: line {} (lock) -> line {} (.await)", idx + 1, check_idx + 1),
                        lock_type,
                        hazard_description: format!(
                            "Synchronous lock guard acquired at line {} may be held across '.await' at line {}.",
                            idx + 1, check_idx + 1
                        ),
                        thread_starvation_risk: "CRITICAL: Holding synchronous locks across .await blocks Tokio worker threads from yielding, causing reactor thread starvation and eventual deadlocks.".to_string(),
                        recommended_fix: "Scope the lock guard inside a standalone block `{ let mut g = lock.lock(); ... }` before calling .await, or replace with 'tokio::sync::Mutex'.".to_string(),
                    });
                    break;
                }
            }
        }
    }
}

fn scan_dir_recursive(dir: &Path, hazards: &mut Vec<LockAwaitHazard>, total: &mut usize) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan_dir_recursive(&path, hazards, total);
            } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                *total += 1;
                if let Ok(content) = fs::read_to_string(&path) {
                    scan_text_for_lock_await(&content, &path.display().to_string(), hazards);
                }
            }
        }
    }
}

pub fn detect_lock_await(file_path: Option<&str>, code_snippet: Option<&str>) -> LockAwaitReport {
    let mut hazards = Vec::new();
    let mut total_scanned = 0;

    if let Some(snippet) = code_snippet {
        total_scanned += 1;
        scan_text_for_lock_await(snippet, "inline_snippet", &mut hazards);
    }

    if let Some(path_str) = file_path {
        let path = Path::new(path_str);
        if path.is_file() {
            if let Ok(content) = fs::read_to_string(path) {
                total_scanned += 1;
                scan_text_for_lock_await(&content, path_str, &mut hazards);
            }
        } else if path.is_dir() {
            scan_dir_recursive(path, &mut hazards, &mut total_scanned);
        }
    }

    let risk_summary = if hazards.is_empty() {
        "CLEAN: No synchronous locks detected held across .await points.".to_string()
    } else {
        format!(
            "FOUND {} HAZARD(S): High probability of Tokio reactor worker starvation or Future !Send compilation errors.",
            hazards.len()
        )
    };

    let remediation_example = r#"// INCORRECT (Holds sync lock across .await):
async fn handle_bad(data: Arc<std::sync::Mutex<State>>) {
    let mut guard = data.lock().unwrap();
    guard.counter += 1;
    remote_http_call().await; // DEADLOCK / THREAD STARVATION HAZARD!
}

// CORRECT (Scoped RAII drop before .await):
async fn handle_good(data: Arc<std::sync::Mutex<State>>) {
    {
        let mut guard = data.lock().unwrap();
        guard.counter += 1;
    } // Guard dropped here!
    remote_http_call().await; // Safe: worker thread yields freely
}
"#
    .to_string();

    LockAwaitReport {
        total_scanned,
        hazard_count: hazards.len(),
        hazards,
        risk_summary,
        suggested_remediation: remediation_example,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_sync_lock_across_await() {
        let code = r#"
            async fn bad_handler(state: Arc<Mutex<MyState>>) {
                let mut guard = state.lock().unwrap();
                guard.update();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        "#;

        let report = detect_lock_await(None, Some(code));
        assert_eq!(report.hazard_count, 1);
        assert!(report.risk_summary.contains("FOUND 1 HAZARD"));
        assert!(report.hazards[0].hazard_description.contains(".await"));
    }

    #[test]
    fn test_clean_when_tokio_mutex_used() {
        let code = r#"
            async fn good_handler(state: Arc<tokio::sync::Mutex<MyState>>) {
                let mut guard = state.lock().await;
                guard.update();
            }
        "#;

        let report = detect_lock_await(None, Some(code));
        assert_eq!(report.hazard_count, 0);
        assert!(report.risk_summary.contains("CLEAN"));
    }

    #[test]
    fn test_allows_scoped_raii_lock_before_await() {
        let code = r#"
            async fn scoped_handler(state: Arc<std::sync::Mutex<MyState>>) {
                {
                    let mut guard = state.lock().unwrap();
                    guard.update();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        "#;

        let report = detect_lock_await(None, Some(code));
        assert_eq!(report.hazard_count, 0);
    }
}
