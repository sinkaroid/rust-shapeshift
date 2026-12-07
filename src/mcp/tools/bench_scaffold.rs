use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct BenchmarkScaffoldReport {
    pub benchmark_type: String,
    pub target_name: String,
    pub cargo_toml_snippet: String,
    pub harness_code: String,
    pub run_command: String,
    pub profiling_guidance: Vec<String>,
}

pub fn scaffold_benchmark_profile(
    benchmark_type: &str,
    target_name: &str,
) -> BenchmarkScaffoldReport {
    let clean_type = benchmark_type.trim().to_lowercase();
    let clean_target = if target_name.trim().is_empty() {
        "memory_benchmark"
    } else {
        target_name.trim()
    };

    match clean_type.as_str() {
        "dhat" | "dhat_heap" => {
            let cargo_toml = r#"[dev-dependencies]
dhat = "0.3"

[profile.release]
debug = 1 # Required for DHAT stack backtraces
"#.to_string();

            let harness = format!(
                r#"#[cfg(feature = "dhat-heap")]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

#[test]
fn test_{clean_target}_heap_profile() {{
    #[cfg(feature = "dhat-heap")]
    let _profiler = dhat::Profiler::new_heap();

    // 1. Invoke your target code under benchmark
    let output = black_box_workload();

    // 2. DHAT produces dhat-heap.json upon dropping _profiler
    assert!(!output.is_empty());
}}

fn black_box_workload() -> Vec<u8> {{
    // Replace with your actual parsing, deserialization, or transformation logic
    let mut buffer = Vec::with_capacity(1024);
    buffer.extend_from_slice(b"sample_payload");
    buffer
}}
"#
            );

            let guidance = vec![
                "DHAT tracks exact allocation sites, peak heap bytes, block counts, and short-lived temporary churn.".to_string(),
                "Open 'https://nnethercote.github.io/dh_view/viewer.html' and drag-and-drop the generated 'dhat-heap.json' to visualize flamegraphs.".to_string(),
                "Set 'debug = 1' in [profile.release] so DHAT can resolve symbol function names without bloating release binary size.".to_string(),
            ];

            BenchmarkScaffoldReport {
                benchmark_type: "dhat_heap".to_string(),
                target_name: clean_target.to_string(),
                cargo_toml_snippet: cargo_toml,
                harness_code: harness,
                run_command: "cargo test --features dhat-heap --release -- --nocapture".to_string(),
                profiling_guidance: guidance,
            }
        }
        "jemalloc" | "jemalloc_ctl" => {
            let cargo_toml = r#"[dependencies]
tikv-jemallocator = "0.6"
tikv-jemalloc-ctl = "0.6"
"#.to_string();

            let harness = format!(
                r#"use tikv_jemalloc_ctl::{{epoch, stats}};

#[global_allocator]
static ALLOC: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

pub fn print_heap_stats(label: &str) {{
    // Advance epoch to refresh internal jemalloc metric buffers
    if let Err(e) = epoch::advance() {{
        println!("[{{label}}] Skipping stale epoch refresh: {{e}}");
    }}

    let allocated = stats::allocated::read().unwrap_or(0);
    let active = stats::active::read().unwrap_or(0);
    let resident = stats::resident::read().unwrap_or(0);

    println!(
        "[{{label}}] Allocated: {{:.2}} MB | Active: {{:.2}} MB | Resident: {{:.2}} MB",
        allocated as f64 / 1_048_576.0,
        active as f64 / 1_048_576.0,
        resident as f64 / 1_048_576.0,
    );
}}

#[test]
fn test_{clean_target}_live_jemalloc() {{
    print_heap_stats("Baseline");
    let mut data = Vec::with_capacity(1_000_000);
    data.resize(1_000_000, 42u8);
    print_heap_stats("After 1MB allocation");
    drop(data);
    print_heap_stats("After drop");
}}
"#
            );

            let guidance = vec![
                "Live stats reading introduces virtually zero latency (<50ns) and can safely run inside production telemetry endpoints.".to_string(),
                "Difference between 'resident' and 'allocated' measures fragmentation and unreturned OS pages.".to_string(),
                "Set MALLOC_CONF='background_thread:true,dirty_decay_ms:1000' in runtime container for aggressive automatic page return.".to_string(),
            ];

            BenchmarkScaffoldReport {
                benchmark_type: "jemalloc_ctl".to_string(),
                target_name: clean_target.to_string(),
                cargo_toml_snippet: cargo_toml,
                harness_code: harness,
                run_command: "cargo test --release -- --nocapture".to_string(),
                profiling_guidance: guidance,
            }
        }
        _ /* criterion / default */ => {
            let cargo_toml = format!(
                r#"[dev-dependencies]
criterion = {{ version = "0.5", features = ["html_reports", "async_tokio"] }}

[[bench]]
name = "{clean_target}"
harness = false
"#
            );

            let harness = format!(
                r#"use criterion::{{black_box, criterion_group, criterion_main, Criterion}};

fn bench_{clean_target}(c: &mut Criterion) {{
    let mut group = c.benchmark_group("{clean_target}");

    // Warm-up and configuration
    group.warm_up_time(std::time::Duration::from_millis(500));
    group.measurement_time(std::time::Duration::from_secs(3));

    group.bench_function("hot_path_throughput", |b| {{
        b.iter(|| {{
            // Replace with target code to measure
            let sample_input = black_box("sample input data string");
            black_box(sample_input.len())
        }});
    }});

    group.finish();
}}

criterion_group!(benches, bench_{clean_target});
criterion_main!(benches);
"#
            );

            let guidance = vec![
                "Always wrap input data and return values with 'criterion::black_box' to prevent the LLVM optimizer from eliding computation.".to_string(),
                "HTML benchmark charts and statistical regressions are generated automatically in 'target/criterion/'.".to_string(),
                "Execute with '-- --save-baseline main' to establish comparison baselines before applying memory optimizations.".to_string(),
            ];

            BenchmarkScaffoldReport {
                benchmark_type: "criterion".to_string(),
                target_name: clean_target.to_string(),
                cargo_toml_snippet: cargo_toml,
                harness_code: harness,
                run_command: format!("cargo bench --bench {clean_target}"),
                profiling_guidance: guidance,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_criterion_scaffold() {
        let report = scaffold_benchmark_profile("criterion", "parse_json");
        assert_eq!(report.benchmark_type, "criterion");
        assert!(report.cargo_toml_snippet.contains("name = \"parse_json\""));
        assert!(report.harness_code.contains("criterion_group!"));
        assert!(
            report
                .run_command
                .contains("cargo bench --bench parse_json")
        );
    }

    #[test]
    fn test_dhat_scaffold() {
        let report = scaffold_benchmark_profile("dhat", "alloc_test");
        assert_eq!(report.benchmark_type, "dhat_heap");
        assert!(report.cargo_toml_snippet.contains("dhat = \"0.3\""));
        assert!(report.harness_code.contains("dhat::Alloc"));
    }
}
