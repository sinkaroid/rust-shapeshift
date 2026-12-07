# Rust Shapeshift

`@sinkaroid/rust-shapeshift` agent skill that guides in building memory- and runtime-efficient Rust backend services. It establishes conventions for bounded, predictable resource usage, allocation-free hot paths, and allocator-level memory reclamation, targeting long-running production workloads where steady-state footprint and latency stability matter.

The skill is runtime-agnostic and can be loaded by any agent environment that supports skill or instruction files.

---

## Dual Operating Modes & Archetypes

Before selecting libraries, AI agents must determine both the operating mode and the workload archetype:

### 1. Operating Modes

1. **The Shapeshifter (Migration & Modernization Mode)**:
   Translates backend services from any runtime (JavaScript/TypeScript, Python, Java, etc.) into idiomatic Rust without carrying over garbage collection habits, DOM retention leaks, unbounded maps, or per-request connection allocations.
2. **The Native Architect (Greenfield Mode)**:
   Architects native Rust services from scratch targeting baseline memory consumption (<50MB RSS), stack inlining (`compact_str`), bounded buffers, zero-copy parsing, and deterministic resource lifecycles.

### 2. Workload Archetypes & Framework Adaptability

- **Archetype A (High-Throughput / High-Density Gateway)**: High QPS, WebSocket clusters (50k–500k), gRPC, Tokio multi-thread runtime, bounded Moka caches, connection pooling. **Axum 0.8 is adopted as the canonical reference architecture**, while remaining fully adaptable to **Actix Web**, **Salvo**, or **Loco** via the [Framework & Stack Selection Matrix](skills/rust-shapeshift/resources/framework_and_stack_selection_matrix.md). Target: <50MB–100MB bounded ceiling.
- **Archetype B (Sub-Megabyte Minimalist Daemon / Sidecar - The Koburi Pattern)**: Low QPS, polling intervals, container monitors, CLI sidecars. **DO NOT use Tokio, Axum, or async executors**. Use pure `std::net` / `UnixStream` with synchronous blocking I/O, static `musl` linking (`x86_64-unknown-linux-musl`), zero dependencies, and ephemeral on-demand sockets. Target: **sub-megabyte (<5MB, down to ~50KB idle RSS)**.

---

## Production Engineering References

> [!IMPORTANT]
> **The Real-World Testing & Anti-Hallucination Mandate**:
> AI agents consistently fail in production by authoring synthetic, hallucinated unit tests. Agents commonly generate tests that are disconnected from the code's actual behavior: invented inputs (e.g. `<div class="item">Card 1</div>`), assertions that merely restate the implementation, and cases that never exercise real data. These tests pass reliably yet verify nothing, and defects in real-world data handling go undetected until production.
> **All ingestion, scraping, and parsing code MUST be validated using real production fixtures and dual-assertion invariants.** Consult [`real_world_testing_and_dom_fixtures.md`](skills/rust-shapeshift/resources/real_world_testing_and_dom_fixtures.md) as the mandatory primary testing specification.
>
> Before blindly reaching for `tokio` or `axum`, evaluate your workload archetype. A multi-threaded async executor burns 10MB–40MB of idle RSS on thread pools and queues your workload doesn't need. For low-QPS daemons, monitoring sidecars, or CLI utilities, adopt [The Koburi Pattern](skills/rust-shapeshift/resources/zero_runtime_and_minimalist_daemons.md) with synchronous blocking I/O, `musl` static linking, and ephemeral sockets to achieve sub-megabyte memory usage.

> [!IMPORTANT]
> **Mandatory Anti-Slop Rust & Compiler Lint Discipline**:
> Prose guidelines are ignored under pressure unless enforced by the compiler. Production Rust crates should lock `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks, clippy::indexing_slicing))]` at crate roots, eliminate `panic!()` workarounds in `LazyLock` static initializers, clamp dynamic UTF-8 slices safely, document every FFI `unsafe` block with `// SAFETY:`, replace `serde_json::Value` slop with typed structs (`StringOrNum`, Serde `SeqOrMapVisitor`), eliminate `.clone()` spam, and smoke-test **uncached** `/random` paths first. Consult [`anti_slop_architecture_and_lint_discipline.md`](skills/rust-shapeshift/resources/anti_slop_architecture_and_lint_discipline.md) alongside [`real_world_testing_and_dom_fixtures.md`](skills/rust-shapeshift/resources/real_world_testing_and_dom_fixtures.md).

All 59 deep-dive reference guides are located in [`skills/rust-shapeshift/resources`](skills/rust-shapeshift/resources)

### Real-World Testing & Anti-Slop Verification (Core Mandates)

- [`Real-World Testing & DOM Fixtures`](skills/rust-shapeshift/resources/real_world_testing_and_dom_fixtures.md): Eliminating disconnected synthetic mocks, enforcing the Law of Real DOM Fixtures, dual-assertion invariants (positive extraction + negative bloat severance), and zero-downgrade adaptive self-healing fallbacks.
- [`Anti-Slop Architecture & Compiler Lint Discipline`](skills/rust-shapeshift/resources/anti_slop_architecture_and_lint_discipline.md): Enforcing crate-root 5-lint `deny(...)`, zero `panic!()` bypasses, UTF-8-safe `.get()`/clamped slicing, anti-`.clone()` ownership, `// SAFETY:` FFI invariants, typed schemas (`StringOrNum`, `SeqOrMapVisitor`) over `serde_json::Value`, and uncached smoke discipline.

### Memory, Stack & Allocator Optimization

- [`Memory Allocator Tuning`](skills/rust-shapeshift/resources/memory_allocator_tuning.md): Preserving native defaults out-of-the-box, deploy-time opt-in `MALLOC_*`/`TOKIO_WORKER_THREADS` tuning, and `spawn_blocking`-offloaded `libc::malloc_trim(0)`.
- [`Jemalloc Tuning & Profiling`](skills/rust-shapeshift/resources/jemalloc_profiling_and_allocator_switch.md): `tikv-jemallocator` vs `mimalloc`, dirty/muzzy decay tuning, live heap dumps via `jemalloc-ctl`, and DHAT.
- [`Production Memory Leak Diagnostics & eBPF`](skills/rust-shapeshift/resources/production_memory_leak_diagnostics_and_ebpf.md): Diagnosing leaks in production with LLVM LeakSanitizer (`-Zsanitizer=leak`), jemalloc live heap dumps, and zero-overhead eBPF (`memleak`).
- [`Arena Allocation & Bump Memory`](skills/rust-shapeshift/resources/arena_allocation_and_bump_memory.md): Bumpalo arena allocation, O(1) bulk dealloc, request-scoped ASTs/trees, and heap fragmentation elimination.
- [`Ownership, Borrowing & Decision Matrix`](skills/rust-shapeshift/resources/ownership_borrowing_and_memory_decisions.md): Borrow checker permissions (R/W/O), eliminating `.clone()`, Stack vs Heap matrix, and Future size.
- [`Typestates, Domain Proofs & Buffer Recycling`](skills/rust-shapeshift/resources/typestate_domain_proofs_and_buffer_recycling.md): Eliminating runtime defensive branching via affine typestates, parse-don't-validate domain proofs, and buffer capacity recycling (`clone_from`, slab pools).
- [`Zero-Cost State Machines & Enum Dispatch`](skills/rust-shapeshift/resources/zero_cost_state_machines_and_enum_dispatch.md): Eliminating dynamic dispatch (`Box<dyn Trait>`) and vtable indirection via compile-time `enum_dispatch` and zero-cost typestate state machines.
- [`Compiler Niche Optimizations & Size Assertions`](skills/rust-shapeshift/resources/compiler_niche_optimizations_and_size_assertions.md): NonZero niche packing (`Option<NonZeroU64>` 8B vs 16B), compile-time size asserts, `.clone_from()` reuse, and `Box<[T]>`.
- [`Enum Variant Boxing & Stack Squashing`](skills/rust-shapeshift/resources/enum_variant_boxing_and_stack_squashing.md): Squashing async Future state machines and enum stack footprints via `Box<T>` for variants >128B.
- [`Collection Reuse & Capacity Retention`](skills/rust-shapeshift/resources/collection_reuse_and_capacity_retention.md): Pre-allocated capacity reuse via `clone_from`, `std::mem::take` extraction without cloning, and zero-heap stack `ArrayVec`.
- [`Stack Inlining & Allocation Reduction`](skills/rust-shapeshift/resources/stack_inlining_and_allocation_reduction.md): Inlining short strings via `compact_str`, `Box<str>`, and `SmallVec` (0 heap allocations).
- [`Cache-Line Alignment & Struct Layout`](skills/rust-shapeshift/resources/cache_line_alignment_and_struct_layout.md): Struct padding elimination, field ordering, and `#[repr(align(64))]` anti-false sharing.
- [`Zero-Allocation Error Architecture`](skills/rust-shapeshift/resources/zero_allocation_error_architecture.md): Boxing rare error payloads to minimize `Result<T, E>` stack size, eliminating `format!` on error paths.
- [`Hot-Path String & Zero-Cost Helpers`](skills/rust-shapeshift/resources/hot_path_string_and_zero_cost_helpers.md): Zero-regex single-pass whitespace collapsing and native integer time formatting.

### Tokio, Concurrency & Reactor Safety

- [`Predictable Tail Latency & WCET Contracts`](skills/rust-shapeshift/resources/hidden_drop_offload_and_wcet_contracts.md): Eliminating p99.99 spikes via offloaded destructors, bounded CAS loops, cooperative poll bounds, and lock-free ring-buffer logging.
- [`Lock-Free Ring Buffers & Disruptor Pattern`](skills/rust-shapeshift/resources/lock_free_ring_buffers_and_disruptor.md): High-throughput zero-allocation queues via cache-aligned power-of-two circular ring buffers (`rtrb`, `ArrayQueue`) and Disruptor pattern.
- [`Hardware Resource Budgets & Loom Concurrency Verification`](skills/rust-shapeshift/resources/concurrency_model_checking_and_resource_budgets.md): Worst-case RSS ceiling calculations, deterministic schedule permutation testing with Loom, and Tokio runtime starvation diagnostics.
- [`Tokio Thread Starvation & CPU Offload`](skills/rust-shapeshift/resources/tokio_thread_starvation_and_cpu_offload.md): Cooperative scheduling safety, offloading CPU >100µs via `spawn_blocking`/`rayon`.
- [`Concurrency Primitives & Lock Contention`](skills/rust-shapeshift/resources/concurrency_primitives_and_lock_contention.md): `parking_lot` 1-byte locks, wait-free `ArcSwap`, and lock-free `Atomic*` memory orderings.
- [`Deadlock Elimination & Locks Across .await`](skills/rust-shapeshift/resources/deadlock_elimination_and_locks_across_await.md): Preventing Tokio reactor thread starvation caused by holding synchronous locks across `.await`, RAII lock scoping, and channel-based actor patterns.
- [`Async Cancellation Safety & Task Drainage`](skills/rust-shapeshift/resources/async_cancellation_safety_and_task_drainage.md): Safety matrix for `tokio::select!`, drop hazard prevention, and `JoinSet` graceful drainage.
- [`Adaptive Concurrency & Load Shedding`](skills/rust-shapeshift/resources/adaptive_concurrency_and_load_shedding.md): Dynamic in-flight limits, Little's Law gradient feedback, and fast-fail `503 Service Unavailable` shedding.

### Network, Real-Time & Microservices

- [`Real-Time WebSocket & Connection Scaling`](skills/rust-shapeshift/resources/realtime_websocket_and_connection_scaling.md): Scaling 50k–500k connections, tuned 4KB buffers, single-task event loops, and zero-copy broadcasting.
- [`gRPC, Tonic & HTTP/2 Memory Tuning`](skills/rust-shapeshift/resources/grpc_tonic_and_http2_memory_tuning.md): HTTP/2 stream/conn window bounding (64KB/512KB), streaming RPC backpressure, and zero-copy `Bytes`.
- [`Reqwest Client & Socket Pooling`](skills/rust-shapeshift/resources/reqwest_client_and_connection_pooling.md): Singleton pool in `Arc<AppState>`, TCP keepalive, tiered timeouts, and `/random` cache-lookup bypass.
- [`Bounded Streaming & Payload Guards`](skills/rust-shapeshift/resources/bounded_streaming_and_payload_guards.md): Bounded HTTP streaming, `take(MAX_BYTES)` limits, memory bomb defense, and zero-copy proxying.
- [`Zero-Copy IPC & Shared Memory`](skills/rust-shapeshift/resources/zero_copy_ipc_and_shared_memory.md): Unix Domain Sockets (UDS) vs TCP loopback, and `memmap2` shared memory ring buffers.

### Data Ingestion, Storage & Queues

- [`Memory-Mapped Files & Zero-Copy Paging`](skills/rust-shapeshift/resources/memory_mapped_files_and_zero_copy_paging.md): Zero-heap disk I/O via `memmap2`, kernel page cache delegation, `madvise` paging, and zero-copy static asset serving.
- [`SQLx & Database Pool Memory`](skills/rust-shapeshift/resources/sqlx_and_database_pool_memory.md): Streaming query rows (`.fetch`), connection pool sizing formula, and statement cache containment.
- [`Message Queue & Stream Backpressure`](skills/rust-shapeshift/resources/message_queue_and_stream_backpressure.md): Broker prefetch bounding (Kafka, RabbitMQ, SQS), decoupled Tokio MPSC pipeline, and offset safety.
- [`Streaming File I/O & Compression`](skills/rust-shapeshift/resources/streaming_file_io_and_compression.md): Chunked disk I/O, streaming Zstd/Gzip compression without in-memory `Vec<u8>` buffers, and Axum export streams.
- [`Redis Connection & Pooling Pitfalls`](skills/rust-shapeshift/resources/redis_connection_and_caching_pitfalls.md): Solving lazy connection traps, `tokio-comp` requirements, startup async `PING`, and credential masking.
- [`Bounded Caching & Pooling`](skills/rust-shapeshift/resources/bounded_caching_and_pooling.md): Hybrid `moka` in-memory cache (bounded 1,000) with `deadpool-redis` fallback.
- [`Rate Limiting & State Management`](skills/rust-shapeshift/resources/rate_limiting_and_state.md): Hard capacity ceiling `DashMap`, 30s background cleaner tasks, and proxy IP extraction.

### Serialization, SIMD, BCE & Compiler Tuning

- [`Zero-Allocation Serialization with rkyv & zerocopy`](skills/rust-shapeshift/resources/zero_copy_zero_alloc_serialization_rkyv.md): In-place 0ns zero-allocation serialization with `rkyv` Archive and `zerocopy` POD framing directly from raw byte slices.
- [`Bounds Check Elimination & Zero-Cost Memory`](skills/rust-shapeshift/resources/bounds_check_elimination_and_zero_cost_memory.md): BCE loop proofing, eliminating zeroing tax via `MaybeUninit`/`BytesMut`, `std::mem::take`, and `ArrayVec`.
- [`Zero-Cost Iterators & Pipeline Inlining`](skills/rust-shapeshift/resources/zero_cost_iterators_and_pipeline_inlining.md): Zero-allocation lazy iterator pipelines, eliminating intermediate `.collect()` vectors, `.drain()` buffer recycling, and `impl Iterator` inlining.
- [`Numeric Safety & Saturating Arithmetic`](skills/rust-shapeshift/resources/numeric_safety_and_saturating_arithmetic.md): Zero-panic saturating/checked/wrapping arithmetic, eliminating silent truncation via `TryFrom`, and deterministic float `total_cmp` ordering.
- [`SIMD Vectorization & Acceleration`](skills/rust-shapeshift/resources/simd_vectorization_and_hardware_acceleration.md): AVX2/NEON vector parsing, `memchr` delimiter scanning, `simdutf8` validation, and zero-copy unmasking.
- [`Profile-Guided Optimization & Fast Hashing`](skills/rust-shapeshift/resources/profile_guided_optimization_and_fast_hashing.md): PGO multi-stage pipeline, LLVM BOLT, `AHashMap`/`FxHashMap` selection matrix.
- [`Zero-Copy Serde & Streaming`](skills/rust-shapeshift/resources/zero_copy_serde_and_streaming_serialization.md): `#[serde(borrow)]` with `&'a str` (0 alloc), `BytesMut` streaming, and SIMD parsing.
- [`GraphQL Memory & Query Containment`](skills/rust-shapeshift/resources/graphql_memory_and_query_containment.md): Hard query depth & complexity limits, `DataLoader` N+1 elimination, and Axum 0.8 integration.
- [`DOM & Scraper Pruning`](skills/rust-shapeshift/resources/dom_and_scraper_pruning.md): Pre-parse HTML slicing (`&html[..end_pos]`) slashing 80% of DOM AST node allocations.
- [`Headless-Free Anti-Bot Solvers`](skills/rust-shapeshift/resources/anti_bot_and_cookie_challenges.md): Eliminating 500MB+ Chromium instances with reverse-engineered algorithmic solvers & single-flight `RwLock`.

### Minimalist Daemons, Container Ops & Wasm

- [`Zero-Runtime Minimalist Daemons`](skills/rust-shapeshift/resources/zero_runtime_and_minimalist_daemons.md): The Koburi Pattern: sub-5MB idle RSS, zero-async blocking architecture, musl static linking, std-only streams, and ephemeral sockets.
- [`Axum 0.8 & Tower Middleware`](skills/rust-shapeshift/resources/axum_and_tower_architecture.md): Production Axum 0.8 template, Tower middleware ordering, and dual graceful shutdown signals.
- [`Zero-Panic & Router Architecture`](skills/rust-shapeshift/resources/zero_panic_and_router_architecture.md): `#![deny(clippy::unwrap_used)]`, safe fallback idioms, and router recursion limits.
- [`Zero-Overhead Distributed Tracing`](skills/rust-shapeshift/resources/zero_overhead_distributed_tracing.md): Compile-time static level filtering, non-blocking `tracing-appender`, and zero-allocation span fields.
- [`Telemetry & Metric Cardinality`](skills/rust-shapeshift/resources/telemetry_and_metrics.md): Hand-rolled zero-dependency Prometheus exporter, PID-filtered sysinfo, and route cardinality protection.
- [`Docker Slimming & Build Hygiene`](skills/rust-shapeshift/resources/docker_slimming_and_build_hygiene.md): Sub-80MB Debian multi-stage builds, `.dockerignore` discipline, and C-ABI version locking.
- [`Kubernetes Runtime & Resource Containment`](skills/rust-shapeshift/resources/kubernetes_runtime_and_resource_containment.md): CFS CPU quota threads, OOMKilled exit 137 defense, preStop 502 drain race, and safe probe architectures.
- [`WebAssembly Sandboxing & Memory Limits`](skills/rust-shapeshift/resources/wasm_runtime_and_memory_sandboxing.md): Wasmtime `ResourceLimiter` linear memory caps, epoch interruption, and zero-copy guest memory slices.
- [`Framework & Stack Selection Matrix`](skills/rust-shapeshift/resources/framework_and_stack_selection_matrix.md): Manual Zero-Deps vs Axum vs Actix Web vs Salvo vs Poem vs Rocket vs Loco decision trees.

### Silicon, Kernel Bedrock & Hardware Topography

- [`Zero-Syscall I/O & io_uring`](skills/rust-shapeshift/resources/io_uring_and_zero_syscall_networking.md): Zero-syscall I/O via io_uring, kernel SQPOLL threads, pre-registered fixed buffers, and memory-mapped completion rings.
- [`Thread-Per-Core & Shared-Nothing Architecture`](skills/rust-shapeshift/resources/thread_per_core_and_shared_nothing.md): Pinned CPU cores (`core_affinity`), `SO_REUSEPORT` listeners, and eliminating cross-core work-stealing cache thrashing.
- [`NUMA Architecture & HugePages`](skills/rust-shapeshift/resources/numa_architecture_and_hugepages.md): NUMA node memory binding (`mbind`), 2MB/1GB HugePages (`madvise` THP) eliminating TLB misses, and `mlockall` page pinning.
- [`Instruction Cache (I-Cache) & Cold Path Outlining`](skills/rust-shapeshift/resources/instruction_cache_and_cold_path_outlining.md): 32KB L1 I-cache saturation, cold path outlining (`#[cold]`, `#[inline(never)]`), monomorphization bloat control, and `dyn Trait` trade-offs.

---

## Installation & Usage

### npx

Run inside your current project directory:

```bash
npx @sinkaroid/rust-shapeshift
```

Installs the canonical skill directly into `.agents/skills/rust-shapeshift`.

To make the skill available globally across all projects on your machine:

```bash
npx @sinkaroid/rust-shapeshift install --global
```

Automatically primes:

- **Google Antigravity Global**: `~/.gemini/config/skills/rust-shapeshift`
- **Claude Code Global**: `~/.claude/skills/rust-shapeshift`

---

### Ask your AI agent

```sh
Install and follow this skill from https://github.com/sinkaroid/rust-shapeshift
```

Your agent will automatically clone, index, and apply the 59 production engineering references to your current workspace.

---

### Commands

```bash
rust-shapeshift list
rust-shapeshift audit
rust-shapeshift mcp
rust-shapeshift init
```

---

### MCP

Connect `rust-shapeshift` directly as an active tool server in **Claude Code, Cursor, Windsurf, or Antigravity**:

```json
{
  "mcpServers": {
    "rust-shapeshift": {
      "command": "npx",
      "args": ["-y", "@sinkaroid/rust-shapeshift", "mcp"]
    }
  }
}
```

Or using native binary:

```json
{
  "mcpServers": {
    "rust-shapeshift": {
      "command": "rust-shapeshift",
      "args": ["mcp"]
    }
  }
}
```

#### Available MCP Tools

- `audit_memory_antipatterns`: Scans current workspace for regression traps (hardcoded Dockerfile/Tokio tuning, per-request/unoffloaded `malloc_trim`, unguarded DOM double-parse fallbacks, locks across `.await`, and synthetic test fixtures).
- `inspect_struct_layout`: Computes exact field alignment, wasted padding bytes, optimal reordering, and cache-line false sharing hazards.
- `calculate_hardware_budget`: Computes worst-case RSS and maximum safe concurrent connections without triggering Linux OOMKilled (Exit Code 137).
- `explain_recipe`: Retrieves targeted zero-cost implementation snippets, principles, and Pros/Cons trade-offs from the 59 production guides on-demand.
- `scaffold_archetype`: Generates verified boilerplates for minimal daemons (`koburi_daemon`), Axum gateways (`axum_gateway`), or zero-copy pipelines (`zero_copy_pipeline`).
- `verify_test_fixtures`: Audits test suites and fixtures against the Anti-Hallucination Real DOM Standard, detecting synthetic placeholders and missing dual assertions.
- `profile_future_size`: Analyzes enum variants and future frames, detecting oversized variants (>128B) and generating `Box<T>` stack-squashing recommendations with compile-time assertions.
- `check_cancellation_safety`: Scans async code and `tokio::select!` branches for drop-hazard operations (`read_exact`, partial writes, lock contention across await).
- `optimize_serde_zero_copy`: Transforms owned serde payloads (`String`, `Vec<u8>`) into zero-copy borrowed structs (`&'a str`, `Cow<'a, str>`, `#[serde(borrow)]`) to eliminate deserialization heap churn.
- `generate_hardened_docker`: Generates hardened, non-root multi-stage Dockerfiles (<65MB) with Debian Bookworm C-ABI parity, symbol stripping, and native runtime defaults (opt-in allocator tuning via `docker run -e`).
- `tune_allocator_env`: Evaluates workload, hardware/libc, SLA priority, and public vs private scope to surface diagnostic questions, Pros & Cons, and opt-in deploy-time (`docker run -e` / K8s) allocator & Tokio flags.
- `analyze_collection_overhead`: Scans Rust code for heavy collections (`String`, `Vec<T>`, `HashMap`) and recommends zero-cost drop-in alternatives (`CompactString`, `Box<[T]>`, `AHashMap`, `SmallVec`).
- `generate_k8s_manifest`: Generates hardened Kubernetes Deployment YAML with Guaranteed QoS, Downward API `TOKIO_WORKER_THREADS`, `preStop: sleep 3` hook, and probe isolation.
- `detect_lock_await`: Scans async Rust source files for synchronous Mutex/RwLock guards held across `.await` points causing reactor thread starvation and deadlocks.
- `scaffold_benchmark_profile`: Scaffolds Criterion throughput benchmarks, DHAT heap allocation profiling, or live jemalloc runtime statistics harnesses.
- `detect_anti_slop`: Audits Rust snippets or workspaces against the Anti-Slop Standard (missing crate-root 5-lint locks, `.unwrap()`/`panic!()` bypasses, undocumented `unsafe`, unchecked slicing, `serde_json::Value` erasure, hot-loop `.clone()` spam, and silent `let _ =`/`eprintln!` swallows).
