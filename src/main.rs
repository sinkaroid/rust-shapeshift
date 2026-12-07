#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::undocumented_unsafe_blocks,
        clippy::indexing_slicing,
        clippy::string_slice
    )
)]

mod mcp;

use include_dir::{Dir, include_dir};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

static SKILL_DIR: Dir = include_dir!("$CARGO_MANIFEST_DIR/skills/rust-shapeshift");

const VERSION: &str = env!("CARGO_PKG_VERSION");

const REFERENCES: &[(&str, &str)] = &[
    (
        "real_world_testing_and_dom_fixtures.md",
        "The Law of Real DOM Fixtures, dual-assertion invariants, and zero-downgrade adaptive fallbacks",
    ),
    (
        "anti_slop_architecture_and_lint_discipline.md",
        "Crate-root 6-lint enforcement, zero panic!() bypasses, UTF-8 safe slicing, and typed schemas",
    ),
    (
        "dom_and_scraper_pruning.md",
        "Pre-parse HTML slicing (&html[..end_pos]), static LazyLock selectors",
    ),
    (
        "ownership_borrowing_and_memory_decisions.md",
        "Borrow checker permissions (R/W/O), .clone() elimination, Stack vs Heap",
    ),
    (
        "stack_inlining_and_allocation_reduction.md",
        "Zero-allocation types, compact_str, Box<str>, SmallVec heap churn",
    ),
    (
        "concurrency_primitives_and_lock_contention.md",
        "Selection matrix, parking_lot, ArcSwap, atomic ordering",
    ),
    (
        "async_cancellation_safety_and_task_drainage.md",
        "Cancellation safety matrix, select drop hazards, JoinSet drainage",
    ),
    (
        "zero_copy_serde_and_streaming_serialization.md",
        "Inplace borrowing #[serde(borrow)], from_slice, BytesMut streaming",
    ),
    (
        "cache_line_alignment_and_struct_layout.md",
        "Struct padding elimination, false sharing, repr(align(64))",
    ),
    (
        "zero_allocation_error_architecture.md",
        "Boxing rare error payloads, Result stack minimization",
    ),
    (
        "tokio_thread_starvation_and_cpu_offload.md",
        "Cooperative scheduling, spawn_blocking, rayon, lag tracker",
    ),
    (
        "bounded_streaming_and_payload_guards.md",
        "Bounded streams, take() guards, early-break chunking",
    ),
    (
        "memory_allocator_tuning.md",
        "Native defaults, deploy-time opt-in glibc/Tokio tuning, offloaded malloc_trim",
    ),
    (
        "docker_slimming_and_build_hygiene.md",
        "Sub-80MB images, .dockerignore discipline, cache hygiene",
    ),
    (
        "reqwest_client_and_connection_pooling.md",
        "Singleton pool, keepalive, tiered timeouts, /random lookup bypass",
    ),
    (
        "redis_connection_and_caching_pitfalls.md",
        "Lazy connection traps, tokio-comp, auth URLs, PING",
    ),
    (
        "bounded_caching_and_pooling.md",
        "Hybrid moka + deadpool-redis, credential masking",
    ),
    (
        "rate_limiting_and_state.md",
        "Bounded DashMap, 30s sweeper, proxy IP extraction",
    ),
    (
        "telemetry_and_metrics.md",
        "Zero-dependency Prometheus, PID sysinfo, event loop lag",
    ),
    (
        "anti_bot_and_cookie_challenges.md",
        "Headless-free solver, single-flight RwLock cookies",
    ),
    (
        "hot_path_string_and_zero_cost_helpers.md",
        "Zero-regex whitespace, integer time, static regex, zero-dep validation",
    ),
    (
        "zero_panic_and_router_architecture.md",
        "Zero-panic enforcement, macro recursion, layer order",
    ),
    (
        "axum_and_tower_architecture.md",
        "Axum 0.8 template, Tower middleware, graceful shutdown",
    ),
    (
        "realtime_websocket_and_connection_scaling.md",
        "Tuned WebSocketConfig (4KB buffers), zero-copy fan-out, slow consumer isolation",
    ),
    (
        "graphql_memory_and_query_containment.md",
        "Query depth/complexity limits, DataLoader N+1 elimination, Axum integration",
    ),
    (
        "sqlx_and_database_pool_memory.md",
        "Streaming query rows (.fetch), connection pool sizing, statement cache limits",
    ),
    (
        "jemalloc_profiling_and_allocator_switch.md",
        "tikv-jemallocator vs mimalloc, dirty/muzzy decay tuning, live heap dumps via jemalloc-ctl, DHAT",
    ),
    (
        "grpc_tonic_and_http2_memory_tuning.md",
        "HTTP/2 stream/conn window bounding, streaming RPC backpressure, zero-copy Bytes",
    ),
    (
        "message_queue_and_stream_backpressure.md",
        "Kafka/RabbitMQ bounded prefetch, Tokio mpsc pipeline backpressure, offset safety",
    ),
    (
        "streaming_file_io_and_compression.md",
        "Chunked disk I/O, streaming Zstd/Gzip compression, zero-RAM export streaming",
    ),
    (
        "kubernetes_runtime_and_resource_containment.md",
        "CFS CPU quota threads, OOMKilled exit 137 prevention, preStop 502 drain, probe safety",
    ),
    (
        "simd_vectorization_and_hardware_acceleration.md",
        "AVX2/NEON vector parsing, memchr delimiter scanning, simdutf8, zero-copy unmasking",
    ),
    (
        "zero_overhead_distributed_tracing.md",
        "Compile-time max levels, non-blocking tracing-appender, zero-allocation span fields",
    ),
    (
        "adaptive_concurrency_and_load_shedding.md",
        "Dynamic in-flight limits, Little's Law gradient, fast-fail 503 shedding",
    ),
    (
        "zero_copy_ipc_and_shared_memory.md",
        "Unix Domain Sockets (UDS) vs TCP loopback, memmap2 shared memory buffers",
    ),
    (
        "wasm_runtime_and_memory_sandboxing.md",
        "Wasmtime ResourceLimiter linear memory caps, epoch interruption, zero-copy guest memory",
    ),
    (
        "zero_runtime_and_minimalist_daemons.md",
        "Sub-megabyte (down to ~50KB RSS), zero-async blocking I/O, musl static linking, ephemeral sockets",
    ),
    (
        "compiler_niche_optimizations_and_size_assertions.md",
        "NonZero niche packing, compile-time size asserts, clone_from reuse, Box<[T]>",
    ),
    (
        "arena_allocation_and_bump_memory.md",
        "Bumpalo arena allocation, O(1) bulk dealloc, request-scoped ASTs/trees",
    ),
    (
        "bounds_check_elimination_and_zero_cost_memory.md",
        "BCE loop proofing, eliminating zeroing tax via MaybeUninit, mem::take",
    ),
    (
        "profile_guided_optimization_and_fast_hashing.md",
        "PGO multi-stage pipeline, LLVM BOLT, AHashMap/FxHashMap selection matrix",
    ),
    (
        "hidden_drop_offload_and_wcet_contracts.md",
        "Offloaded destructors, bounded CAS retries, cooperative poll bounds, lock-free ring logging",
    ),
    (
        "typestate_domain_proofs_and_buffer_recycling.md",
        "Affine typestates, parse-don't-validate domain proofs, buffer capacity recycling",
    ),
    (
        "concurrency_model_checking_and_resource_budgets.md",
        "Upfront hardware resource budgets, Loom permutation testing, Tokio starvation diagnostics",
    ),
    (
        "io_uring_and_zero_syscall_networking.md",
        "Zero-syscall I/O via io_uring, SQPOLL kernel threads, pre-registered buffers",
    ),
    (
        "thread_per_core_and_shared_nothing.md",
        "Thread-per-core, core_affinity pinning, SO_REUSEPORT, zero work-stealing",
    ),
    (
        "numa_architecture_and_hugepages.md",
        "NUMA node memory binding (mbind), 2MB HugePages, TLB cache saturation",
    ),
    (
        "instruction_cache_and_cold_path_outlining.md",
        "32KB L1 I-cache saturation, cold path outlining, monomorphization bloat control",
    ),
    (
        "framework_and_stack_selection_matrix.md",
        "Manual zero-deps vs Axum vs Actix vs Salvo vs Poem vs Rocket vs Loco selection matrix",
    ),
    (
        "enum_variant_boxing_and_stack_squashing.md",
        "Squash async Future and enum footprints via Box<T> for variants >128B",
    ),
    (
        "zero_cost_iterators_and_pipeline_inlining.md",
        "Monomorphized lazy iterator pipelines, .drain() recycling, and zero-intermediate collect",
    ),
    (
        "deadlock_elimination_and_locks_across_await.md",
        "Eliminate reactor freezes by preventing synchronous locks across .await and using channel actors",
    ),
    (
        "numeric_safety_and_saturating_arithmetic.md",
        "Zero-panic saturating/checked math, safe TryFrom narrowing, and f64::total_cmp ordering",
    ),
    (
        "collection_reuse_and_capacity_retention.md",
        "Buffer recycling via clone_from, std::mem::take extraction, and stack-only ArrayVec",
    ),
    (
        "memory_mapped_files_and_zero_copy_paging.md",
        "Zero-heap disk I/O via memmap2, kernel page cache delegation, and madvise paging",
    ),
    (
        "zero_copy_zero_alloc_serialization_rkyv.md",
        "In-place 0ns zero-allocation serialization with rkyv Archive and zerocopy POD framing",
    ),
    (
        "lock_free_ring_buffers_and_disruptor.md",
        "High-throughput zero-allocation queues via cache-aligned circular ring buffers and Disruptor",
    ),
    (
        "production_memory_leak_diagnostics_and_ebpf.md",
        "Production memory leak diagnostics with LeakSanitizer, jemalloc-ctl, and eBPF memleak",
    ),
    (
        "zero_cost_state_machines_and_enum_dispatch.md",
        "Eliminating dynamic dispatch vtables via compile-time enum_dispatch and typestates",
    ),
];

fn print_help() {
    println!(
        "\x1b[1;36m🦀 Rust Shapeshift v{VERSION}\x1b[0m
Universal AI Agent Skill & CLI for Optimal Memory & Runtime Efficiency in Rust

\x1b[1mUSAGE:\x1b[0m
  rust-shapeshift [COMMAND] [OPTIONS]

\x1b[1mCOMMANDS:\x1b[0m
  \x1b[32minit\x1b[0m              Prime current directory with .agents/skills and AI rules
  \x1b[32minstall --global\x1b[0m  Install skill globally (~/.gemini/config and ~/.claude)
  \x1b[32mlist\x1b[0m              List all 59 deep-dive production reference guides
  \x1b[32maudit\x1b[0m             Audit current Rust project for memory efficiency anti-patterns
  \x1b[32mmcp\x1b[0m               Start Model Context Protocol (MCP) server over stdio
  \x1b[32mhelp\x1b[0m              Display this help message
  \x1b[32mversion\x1b[0m           Display package version

\x1b[1mOPTIONS:\x1b[0m
  --target, -t <DIR>  Specify custom target directory for init
  --global, -g        Target global agent configurations
  -h, --help          Show help
  -v, --version       Show version
"
    );
}

fn extract_skill(dest: &Path) -> std::io::Result<()> {
    if !dest.exists() {
        fs::create_dir_all(dest)?;
    }
    SKILL_DIR.extract(dest)?;
    Ok(())
}

fn cmd_init(target_dir: &Path) {
    println!(
        "\x1b[36m⚡ Priming project for optimal Rust efficiency: {}\x1b[0m",
        target_dir.display()
    );

    let dest_agent = target_dir
        .join(".agents")
        .join("skills")
        .join("rust-shapeshift");

    if let Err(e) = extract_skill(&dest_agent) {
        eprintln!("\x1b[31mFailed to install skill: {e}\x1b[0m");
        process::exit(1);
    }
    println!("  \x1b[32m[✓]\x1b[0m Installed: {}", dest_agent.display());

    println!("\n\x1b[1;32m✅ Successfully primed repository!\x1b[0m");
    println!("Rust Shapeshift skill is active in .agents/skills/rust-shapeshift.\n");
}

fn cmd_install_global() {
    let home = env::var("USERPROFILE")
        .or_else(|_| env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    let home_path = PathBuf::from(home);

    let mut installed = false;

    // 1. Antigravity Global
    let agy_dest = home_path
        .join(".gemini")
        .join("config")
        .join("skills")
        .join("rust-shapeshift");
    match extract_skill(&agy_dest) {
        Ok(_) => {
            println!(
                "  \x1b[32m[✓]\x1b[0m Antigravity Global: {}",
                agy_dest.display()
            );
            installed = true;
        }
        Err(e) => eprintln!("  \x1b[31m[✗]\x1b[0m Antigravity Global failed: {e}"),
    }

    // 2. Claude Code Global
    let claude_dest = home_path
        .join(".claude")
        .join("skills")
        .join("rust-shapeshift");
    match extract_skill(&claude_dest) {
        Ok(_) => {
            println!(
                "  \x1b[32m[✓]\x1b[0m Claude Code Global: {}",
                claude_dest.display()
            );
            installed = true;
        }
        Err(e) => eprintln!("  \x1b[31m[✗]\x1b[0m Claude Code Global failed: {e}"),
    }

    if installed {
        println!("\n\x1b[1;32m✅ Successfully installed Rust Shapeshift globally!\x1b[0m\n");
    } else {
        eprintln!("\n\x1b[31mFailed to install globally.\x1b[0m\n");
        process::exit(1);
    }
}

fn cmd_list() {
    println!(
        "\x1b[1;36m📚 Rust Shapeshift: {} Production Engineering References\x1b[0m\n",
        REFERENCES.len()
    );
    for (i, (file, desc)) in REFERENCES.iter().enumerate() {
        println!("  \x1b[33m{:2}.\x1b[0m \x1b[1m{:<48}\x1b[0m", i + 1, file);
        println!("      └─ \x1b[2m{}\x1b[0m", desc);
    }
    println!();
}

fn cmd_audit() {
    println!(
        "\x1b[1;36m🔍 Auditing current directory for memory & runtime anti-patterns...\x1b[0m\n"
    );
    let report = mcp::tools::audit::run_audit(".");

    if report.issues.is_empty() {
        println!("  \x1b[32m[✓] No critical memory or regression anti-patterns detected!\x1b[0m\n");
        return;
    }

    for issue in &report.issues {
        println!(
            "  \x1b[33m[{}] {}:\x1b[0m {}",
            issue.severity, issue.file, issue.title
        );
        println!("      └─ {}", issue.recommendation);
    }
    println!("\n  \x1b[1m{}\x1b[0m\n", report.summary);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");

    match cmd {
        "-h" | "--help" | "help" => print_help(),
        "-v" | "--version" | "version" => println!("rust-shapeshift {VERSION}"),
        "list" => cmd_list(),
        "audit" | "check" => cmd_audit(),
        "mcp" | "server" => {
            if let Err(e) = mcp::run_mcp_server(&SKILL_DIR, VERSION) {
                eprintln!("\x1b[31mMCP server error: {e}\x1b[0m");
                process::exit(1);
            }
        }
        "install" => {
            if args.iter().any(|a| a == "--global" || a == "-g") {
                cmd_install_global();
            } else {
                let target = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                cmd_init(&target);
            }
        }
        "init" | "" => {
            if args.iter().any(|a| a == "--global" || a == "-g") {
                cmd_install_global();
            } else {
                let mut target = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                if let Some(pos) = args.iter().position(|a| a == "--target" || a == "-t")
                    && let Some(val) = args.get(pos + 1)
                {
                    target = PathBuf::from(val);
                }
                cmd_init(&target);
            }
        }
        other => {
            eprintln!("\x1b[31mUnknown command: {other}\x1b[0m");
            print_help();
            process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_59_references_match_embedded_resources() {
        let resources = SKILL_DIR
            .get_dir("resources")
            .expect("Embedded resources directory must exist");
        let embedded_files: Vec<&str> = resources
            .files()
            .filter_map(|f| f.path().file_name().and_then(|s| s.to_str()))
            .collect();

        assert_eq!(REFERENCES.len(), 59, "Expected 59 registered guides");
        assert_eq!(
            embedded_files.len(),
            59,
            "Expected 59 embedded markdown files"
        );

        for (file, _) in REFERENCES {
            assert!(
                embedded_files.contains(file),
                "Reference '{file}' missing from embedded skills/rust-shapeshift/resources/"
            );
        }
    }
}
