pub mod allocator_tune;
pub mod anti_slop;
pub mod audit;
pub mod bench_scaffold;
pub mod budget;
pub mod cancellation;
pub mod collection_analyzer;
pub mod docker_gen;
pub mod future_profiler;
pub mod k8s_gen;
pub mod lock_await;
pub mod recipes;
pub mod scaffold;
pub mod struct_layout;
pub mod test_verifier;
pub mod zero_copy;

use crate::mcp::protocol::{PropertySchema, ToolCallResult, ToolDefinition, ToolInputSchema};
use include_dir::Dir;

pub fn get_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "audit_memory_antipatterns".to_string(),
            description: "Scans Rust workspace files for memory regressions and Rust Anti-Slop violations (hardcoded Dockerfile/Tokio overrides, unoffloaded malloc_trim, unguarded DOM double-parse, locks across .await, panic!()/unsafe/indexing slop, and serde_json::Value abuse)".to_string(),
            input_schema: ToolInputSchema::object(
                vec![(
                    "path",
                    PropertySchema::typed(
                        "string",
                        "Path to the Rust workspace to audit (defaults to current directory '.')",
                    ),
                )],
                &[],
            ),
        },
        ToolDefinition {
            name: "inspect_struct_layout".to_string(),
            description: "Computes exact field alignment, wasted padding bytes, optimal reordering, and cache-line false sharing hazards for Rust structs".to_string(),
            input_schema: ToolInputSchema::object(
                vec![(
                    "struct_code",
                    PropertySchema::typed("string", "Rust struct definition code to analyze"),
                )],
                &["struct_code"],
            ),
        },
        ToolDefinition {
            name: "calculate_hardware_budget".to_string(),
            description: "Calculates worst-case RSS and maximum safe concurrent connections without triggering Linux OOMKilled (Exit Code 137)".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "ram_mb",
                        PropertySchema::typed(
                            "number",
                            "Available container RAM in megabytes (e.g. 128, 256, 512)",
                        ),
                    ),
                    (
                        "target_concurrency",
                        PropertySchema::typed(
                            "integer",
                            "Desired concurrent connections or tasks (e.g. 10000, 50000)",
                        ),
                    ),
                    (
                        "service_type",
                        PropertySchema::enum_str(
                            "Service workload type: 'websocket', 'rest', 'grpc', or 'koburi'",
                            &["websocket", "rest", "grpc", "koburi"],
                        ),
                    ),
                    (
                        "shared_host_reserve_mb",
                        PropertySchema::typed(
                            "number",
                            "RAM in MB reserved for co-located services on the same host (e.g. Redis, Postgres, reverse proxy)",
                        ),
                    ),
                    (
                        "allocator",
                        PropertySchema::typed(
                            "string",
                            "Allocator in use: 'glibc', 'jemalloc', or 'musl'",
                        ),
                    ),
                ],
                &["ram_mb", "target_concurrency", "service_type"],
            ),
        },
        ToolDefinition {
            name: "explain_recipe".to_string(),
            description: "Retrieves targeted zero-cost implementation snippets and principles from the 59 Rust Shapeshift production guides".to_string(),
            input_schema: ToolInputSchema::object(
                vec![(
                    "query",
                    PropertySchema::typed(
                        "string",
                        "Topic to search (e.g. 'anti-slop', 'typed schemas', 'jemalloc', 'ring buffer', 'pre-parse slicing', 'rkyv', 'cancellation safety')",
                    ),
                )],
                &["query"],
            ),
        },
        ToolDefinition {
            name: "scaffold_archetype".to_string(),
            description: "Generates production-verified boilerplate files for high-efficiency Rust service archetypes".to_string(),
            input_schema: ToolInputSchema::object(
                vec![(
                    "archetype",
                    PropertySchema::enum_str(
                        "Target archetype: 'koburi_daemon' (<1MB), 'axum_gateway' (Axum 0.8), or 'zero_copy_pipeline'",
                        &["koburi_daemon", "axum_gateway", "zero_copy_pipeline"],
                    ),
                )],
                &["archetype"],
            ),
        },
        ToolDefinition {
            name: "verify_test_fixtures".to_string(),
            description: "Audits Rust test suites and fixtures against the Anti-Hallucination Real DOM Standard, detecting synthetic placeholders and missing dual assertions".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "target_path",
                        PropertySchema::typed(
                            "string",
                            "Path to test file or directory to scan (defaults to 'tests')",
                        ),
                    ),
                    (
                        "test_code",
                        PropertySchema::typed(
                            "string",
                            "Optional inline test code snippet to inspect directly",
                        ),
                    ),
                ],
                &[],
            ),
        },
        ToolDefinition {
            name: "profile_future_size".to_string(),
            description: "Analyzes Rust enum variants and async types to detect oversized variants (>128B), generating Box<T> stack-squashing recommendations and static compile-time assertions".to_string(),
            input_schema: ToolInputSchema::object(
                vec![(
                    "type_code",
                    PropertySchema::typed("string", "Rust enum or struct definition code to profile"),
                )],
                &["type_code"],
            ),
        },
        ToolDefinition {
            name: "check_cancellation_safety".to_string(),
            description: "Scans async Rust code and tokio::select! branches for cancellation-unsafe drop hazards (read_exact, partial writes, lock contention across await)".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "file_path",
                        PropertySchema::typed(
                            "string",
                            "Path to Rust source file or directory to inspect",
                        ),
                    ),
                    (
                        "code_snippet",
                        PropertySchema::typed(
                            "string",
                            "Optional inline async code snippet to verify",
                        ),
                    ),
                ],
                &[],
            ),
        },
        ToolDefinition {
            name: "optimize_serde_zero_copy".to_string(),
            description: "Refactors owned serde structs (String, Vec<u8>) into borrowed zero-copy representations (&'a str, Cow<'a, str>, #[serde(borrow)]) to eliminate deserialization heap churn".to_string(),
            input_schema: ToolInputSchema::object(
                vec![(
                    "struct_code",
                    PropertySchema::typed(
                        "string",
                        "Rust struct definition code to optimize for zero-copy deserialization",
                    ),
                )],
                &["struct_code"],
            ),
        },
        ToolDefinition {
            name: "generate_hardened_docker".to_string(),
            description: "Generates hardened, non-root multi-stage Dockerfiles (<65MB) with Debian Bookworm C-ABI parity, symbol stripping, and native runtime defaults (opt-in allocator tuning via docker run -e)".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "binary_name",
                        PropertySchema::typed(
                            "string",
                            "Name of the compiled Rust binary target (e.g. 'axum_gateway', 'koburi_daemon')",
                        ),
                    ),
                    (
                        "enable_tls",
                        PropertySchema::typed(
                            "boolean",
                            "Whether to install ca-certificates and libssl3 in the runner stage (default: true)",
                        ),
                    ),
                    (
                        "glibc_arena_max",
                        PropertySchema::typed(
                            "integer",
                            "Optional explicit ENV MALLOC_ARENA_MAX override in Dockerfile (omit by default to preserve native glibc defaults and configure via docker run -e)",
                        ),
                    ),
                ],
                &["binary_name"],
            ),
        },
        ToolDefinition {
            name: "tune_allocator_env".to_string(),
            description: "Evaluates workload/hardware/blast-radius context and surfaces diagnostic questions, Pros & Cons, and opt-in deploy-time (docker run -e / K8s) allocator & Tokio flags".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "profile",
                        PropertySchema::enum_str(
                            "Tuning mode: 'ask_first' (default — returns diagnostic questions & options), 'high_throughput', 'latency', 'strict_rss', or 'jemalloc'",
                            &[
                                "ask_first",
                                "high_throughput",
                                "latency",
                                "strict_rss",
                                "jemalloc",
                                "k8s_quota",
                            ],
                        ),
                    ),
                    (
                        "cpu_cores",
                        PropertySchema::typed(
                            "integer",
                            "Allocated container vCPU cores (optional; omit to preserve native Tokio available_parallelism())",
                        ),
                    ),
                    (
                        "target_ram_mb",
                        PropertySchema::typed(
                            "number",
                            "Container/VPS memory budget in MB (optional)",
                        ),
                    ),
                    (
                        "custom_mmap_threshold_kb",
                        PropertySchema::typed(
                            "integer",
                            "Custom mmap threshold in KB for strict_rss (default: 128)",
                        ),
                    ),
                    (
                        "libc_target",
                        PropertySchema::typed("string", "Target libc ('glibc' or 'musl')"),
                    ),
                    (
                        "shared_host",
                        PropertySchema::typed(
                            "boolean",
                            "Whether the service shares host RAM/CPU with other services (Redis, DB, proxy)",
                        ),
                    ),
                    (
                        "public_repo",
                        PropertySchema::typed(
                            "boolean",
                            "Whether this is a public OSS repo / published image where hardcoded throttles would regress downstream users",
                        ),
                    ),
                ],
                &[],
            ),
        },
        ToolDefinition {
            name: "analyze_collection_overhead".to_string(),
            description: "Scans Rust code for heavy collections (String, Vec<T>, HashMap) and recommends zero-cost drop-in alternatives (CompactString, Box<[T]>, AHashMap, SmallVec)".to_string(),
            input_schema: ToolInputSchema::object(
                vec![(
                    "code_snippet",
                    PropertySchema::typed(
                        "string",
                        "Rust struct or function code snippet to analyze for collection bloat",
                    ),
                )],
                &["code_snippet"],
            ),
        },
        ToolDefinition {
            name: "generate_k8s_manifest".to_string(),
            description: "Generates hardened Kubernetes Deployment and Service YAML with Guaranteed QoS, Downward API TOKIO_WORKER_THREADS, preStop sleep 3s hook, and probe isolation".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "service_name",
                        PropertySchema::typed(
                            "string",
                            "Name of the service (e.g. 'axum-gateway')",
                        ),
                    ),
                    (
                        "ram_limit_mb",
                        PropertySchema::typed(
                            "integer",
                            "Container RAM limit in MB (default: 128)",
                        ),
                    ),
                    (
                        "cpu_limit",
                        PropertySchema::typed(
                            "string",
                            "Container CPU limit (e.g. '1' or '500m', default: '1')",
                        ),
                    ),
                    (
                        "tokio_worker_threads",
                        PropertySchema::typed(
                            "integer",
                            "Bounded Tokio worker threads (defaults to 2 or CPU core match)",
                        ),
                    ),
                    (
                        "container_port",
                        PropertySchema::typed("integer", "HTTP container port (default: 8080)"),
                    ),
                    (
                        "workload_kind",
                        PropertySchema::enum_str(
                            "Workload type: 'http' (default — includes Service & HTTP probes) or 'worker' (background/queue pod without HTTP Service/probes)",
                            &["http", "worker"],
                        ),
                    ),
                    (
                        "health_path",
                        PropertySchema::typed(
                            "string",
                            "HTTP probe path for http workloads (default: '/health')",
                        ),
                    ),
                ],
                &["service_name"],
            ),
        },
        ToolDefinition {
            name: "detect_lock_await".to_string(),
            description: "Scans Rust source files or snippets for synchronous Mutex/RwLock guards held across .await points causing Tokio reactor starvation and deadlocks".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "file_path",
                        PropertySchema::typed(
                            "string",
                            "Path to Rust file or directory to scan",
                        ),
                    ),
                    (
                        "code_snippet",
                        PropertySchema::typed(
                            "string",
                            "Optional inline async code snippet to inspect",
                        ),
                    ),
                ],
                &[],
            ),
        },
        ToolDefinition {
            name: "scaffold_benchmark_profile".to_string(),
            description: "Scaffolds Criterion throughput benchmarks, DHAT heap allocation profiling, or live jemalloc runtime statistics harnesses".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "benchmark_type",
                        PropertySchema::enum_str(
                            "Profiling framework: 'criterion', 'dhat_heap', or 'jemalloc_ctl'",
                            &["criterion", "dhat_heap", "jemalloc_ctl"],
                        ),
                    ),
                    (
                        "target_name",
                        PropertySchema::typed(
                            "string",
                            "Name of target benchmark suite (e.g. 'parser_throughput', 'alloc_churn')",
                        ),
                    ),
                ],
                &["target_name"],
            ),
        },
        ToolDefinition {
            name: "detect_anti_slop".to_string(),
            description: "Audits Rust code snippets or workspaces against the Anti-Slop Standard: detects missing crate-root 6-lint deny locks, .unwrap()/panic!() bypasses, undocumented unsafe, unchecked slicing, serde_json::Value type erasure, hot-loop .clone() spam, and silent let _ =/eprintln! error swallows".to_string(),
            input_schema: ToolInputSchema::object(
                vec![
                    (
                        "file_path",
                        PropertySchema::typed(
                            "string",
                            "Path to Rust file or workspace directory to inspect (defaults to '.')",
                        ),
                    ),
                    (
                        "code_snippet",
                        PropertySchema::typed(
                            "string",
                            "Optional inline Rust source snippet to inspect directly",
                        ),
                    ),
                ],
                &[],
            ),
        },
    ]
}

pub fn execute_tool(name: &str, args: &serde_json::Value, skill_dir: &Dir) -> ToolCallResult {
    match name {
        "audit_memory_antipatterns" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
            let report = audit::run_audit(path);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize report: {e}")),
            }
        }
        "inspect_struct_layout" => {
            let code = match args.get("struct_code").and_then(|v| v.as_str()) {
                Some(c) => c,
                None => return ToolCallResult::error("Missing required parameter 'struct_code'"),
            };
            let analysis = struct_layout::analyze_struct_layout(code);
            match serde_json::to_string_pretty(&analysis) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize analysis: {e}")),
            }
        }
        "calculate_hardware_budget" => {
            let ram_mb = match args.get("ram_mb").and_then(|v| v.as_f64()) {
                Some(r) => r,
                None => return ToolCallResult::error("Missing required parameter 'ram_mb'"),
            };
            let concurrency = match args.get("target_concurrency").and_then(|v| v.as_u64()) {
                Some(c) => c as usize,
                None => {
                    return ToolCallResult::error(
                        "Missing required parameter 'target_concurrency'",
                    );
                }
            };
            let service = args
                .get("service_type")
                .and_then(|v| v.as_str())
                .unwrap_or("websocket");
            let shared_reserve = args.get("shared_host_reserve_mb").and_then(|v| v.as_f64());
            let allocator = args.get("allocator").and_then(|v| v.as_str());
            let budget = budget::calculate_hardware_budget(
                ram_mb,
                concurrency,
                service,
                shared_reserve,
                allocator,
            );
            match serde_json::to_string_pretty(&budget) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize budget: {e}")),
            }
        }
        "explain_recipe" => {
            let query = match args.get("query").and_then(|v| v.as_str()) {
                Some(q) => q,
                None => return ToolCallResult::error("Missing required parameter 'query'"),
            };
            let matches = recipes::search_recipes(query, skill_dir);
            match serde_json::to_string_pretty(&matches) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize recipes: {e}")),
            }
        }
        "scaffold_archetype" => {
            let archetype = args
                .get("archetype")
                .and_then(|v| v.as_str())
                .unwrap_or("axum_gateway");
            let scaffold = scaffold::scaffold_archetype(archetype);
            match serde_json::to_string_pretty(&scaffold) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize scaffold: {e}")),
            }
        }
        "verify_test_fixtures" => {
            let target_path = args.get("target_path").and_then(|v| v.as_str());
            let test_code = args.get("test_code").and_then(|v| v.as_str());
            let report = test_verifier::verify_test_fixtures(target_path, test_code);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize fixture report: {e}")),
            }
        }
        "profile_future_size" => {
            let type_code = match args.get("type_code").and_then(|v| v.as_str()) {
                Some(c) => c,
                None => return ToolCallResult::error("Missing required parameter 'type_code'"),
            };
            let profile = future_profiler::profile_future_size(type_code);
            match serde_json::to_string_pretty(&profile) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize future profile: {e}")),
            }
        }
        "check_cancellation_safety" => {
            let file_path = args.get("file_path").and_then(|v| v.as_str());
            let code_snippet = args.get("code_snippet").and_then(|v| v.as_str());
            let report = cancellation::check_cancellation_safety(file_path, code_snippet);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize cancellation report: {e}"))
                }
            }
        }
        "optimize_serde_zero_copy" => {
            let struct_code = match args.get("struct_code").and_then(|v| v.as_str()) {
                Some(c) => c,
                None => return ToolCallResult::error("Missing required parameter 'struct_code'"),
            };
            let report = zero_copy::optimize_serde_zero_copy(struct_code);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize zero copy report: {e}"))
                }
            }
        }
        "generate_hardened_docker" => {
            let binary_name = match args.get("binary_name").and_then(|v| v.as_str()) {
                Some(b) => b,
                None => return ToolCallResult::error("Missing required parameter 'binary_name'"),
            };
            let enable_tls = args
                .get("enable_tls")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let glibc_arena_max = args
                .get("glibc_arena_max")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            let manifest =
                docker_gen::generate_hardened_docker(binary_name, enable_tls, glibc_arena_max);
            match serde_json::to_string_pretty(&manifest) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize docker manifest: {e}"))
                }
            }
        }
        "tune_allocator_env" => {
            let profile = args
                .get("profile")
                .and_then(|v| v.as_str())
                .unwrap_or("ask_first");
            let cores = args
                .get("cpu_cores")
                .and_then(|v| v.as_u64())
                .map(|c| c as usize);
            let ram = args.get("target_ram_mb").and_then(|v| v.as_f64());
            let mmap_kb = args
                .get("custom_mmap_threshold_kb")
                .and_then(|v| v.as_u64())
                .map(|m| m as usize);
            let libc_target = args.get("libc_target").and_then(|v| v.as_str());
            let shared_host = args.get("shared_host").and_then(|v| v.as_bool());
            let public_repo = args.get("public_repo").and_then(|v| v.as_bool());
            let report = allocator_tune::tune_allocator_env(
                profile,
                cores,
                ram,
                mmap_kb,
                libc_target,
                shared_host,
                public_repo,
            );
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize allocator report: {e}"))
                }
            }
        }
        "analyze_collection_overhead" => {
            let code = match args.get("code_snippet").and_then(|v| v.as_str()) {
                Some(c) => c,
                None => return ToolCallResult::error("Missing required parameter 'code_snippet'"),
            };
            let report = collection_analyzer::analyze_collection_overhead(code);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize collection report: {e}"))
                }
            }
        }
        "generate_k8s_manifest" => {
            let service_name = match args.get("service_name").and_then(|v| v.as_str()) {
                Some(s) => s,
                None => return ToolCallResult::error("Missing required parameter 'service_name'"),
            };
            let ram_mb = args
                .get("ram_limit_mb")
                .and_then(|v| v.as_u64())
                .unwrap_or(128) as usize;
            let cpu_limit = args
                .get("cpu_limit")
                .and_then(|v| v.as_str())
                .unwrap_or("1");
            let threads = args
                .get("tokio_worker_threads")
                .and_then(|v| v.as_u64())
                .map(|t| t as usize);
            let port = args
                .get("container_port")
                .and_then(|v| v.as_u64())
                .unwrap_or(8080) as u16;
            let workload_kind = args.get("workload_kind").and_then(|v| v.as_str());
            let health_path = args.get("health_path").and_then(|v| v.as_str());
            let report = k8s_gen::generate_k8s_manifest(
                service_name,
                ram_mb,
                cpu_limit,
                threads,
                port,
                workload_kind,
                health_path,
            );
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => ToolCallResult::error(format!("Failed to serialize k8s manifest: {e}")),
            }
        }
        "detect_lock_await" => {
            let file_path = args.get("file_path").and_then(|v| v.as_str());
            let code_snippet = args.get("code_snippet").and_then(|v| v.as_str());
            let report = lock_await::detect_lock_await(file_path, code_snippet);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize lock await report: {e}"))
                }
            }
        }
        "scaffold_benchmark_profile" => {
            let bench_type = args
                .get("benchmark_type")
                .and_then(|v| v.as_str())
                .unwrap_or("criterion");
            let target_name = match args.get("target_name").and_then(|v| v.as_str()) {
                Some(t) => t,
                None => return ToolCallResult::error("Missing required parameter 'target_name'"),
            };
            let report = bench_scaffold::scaffold_benchmark_profile(bench_type, target_name);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize benchmark report: {e}"))
                }
            }
        }
        "detect_anti_slop" => {
            let file_path = args.get("file_path").and_then(|v| v.as_str());
            let code_snippet = args.get("code_snippet").and_then(|v| v.as_str());
            let report = anti_slop::detect_anti_slop(file_path, code_snippet);
            match serde_json::to_string_pretty(&report) {
                Ok(json) => ToolCallResult::text(json),
                Err(e) => {
                    ToolCallResult::error(format!("Failed to serialize anti-slop report: {e}"))
                }
            }
        }
        _ => ToolCallResult::error(format!("Unknown tool: '{name}'")),
    }
}
