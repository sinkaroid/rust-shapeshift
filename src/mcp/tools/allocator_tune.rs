use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Serialize, Deserialize)]
pub struct AllocatorTuningReport {
    pub profile: String,
    pub allocator_type: String,
    pub env_vars: BTreeMap<String, String>,
    pub dockerfile_snippet: String,
    pub k8s_env_snippet: String,
    pub diagnostic_questions: Vec<String>,
    pub pros_cons: Vec<String>,
    pub trade_offs: Vec<String>,
    pub recommendations: Vec<String>,
}

pub fn tune_allocator_env(
    profile: &str,
    cpu_cores: Option<usize>,
    target_ram_mb: Option<f64>,
    custom_mmap_threshold_kb: Option<usize>,
    libc_target: Option<&str>,
    shared_host: Option<bool>,
    public_repo: Option<bool>,
) -> AllocatorTuningReport {
    let clean_profile = profile.trim().to_lowercase();
    let ram = target_ram_mb.map(|r| r.max(16.0));
    let libc_note = libc_target.unwrap_or("glibc").trim().to_lowercase();
    let is_public = public_repo.unwrap_or(false);
    let is_shared = shared_host.unwrap_or(false);

    let mut env_vars = BTreeMap::new();
    let mut diagnostic_questions = Vec::new();
    let mut pros_cons = Vec::new();
    let mut trade_offs = Vec::new();
    let mut recommendations = Vec::new();
    let allocator_type;

    if libc_note == "musl" {
        allocator_type = "musl (mallocng)".to_string();
        pros_cons.push(
            "PRO: Static musl binaries have tiny footprints (<5MB) and zero glibc ABI mismatch."
                .to_string(),
        );
        pros_cons.push("CON: glibc MALLOC_* env vars and libc::malloc_trim(0) do NOT exist on musl; multi-thread allocation contention is 30%-50% slower.".to_string());
        recommendations.push("Do NOT set glibc MALLOC_ARENA_MAX or MALLOC_MMAP_THRESHOLD_ on musl—they are ignored. Use Koburi std::net or switch to Debian bookworm-slim (glibc) / jemalloc for high concurrency.".to_string());
    } else {
        match clean_profile.as_str() {
            "strict_rss" | "memory_constrained" | "low_consume" | "rss" => {
                allocator_type = "glibc (opt-in tight-RSS)".to_string();
                let mmap_kb = custom_mmap_threshold_kb.unwrap_or(128);
                let mmap_bytes = mmap_kb * 1024;

                env_vars.insert("MALLOC_ARENA_MAX".to_string(), "2".to_string());
                env_vars.insert("MALLOC_MMAP_THRESHOLD_".to_string(), mmap_bytes.to_string());
                env_vars.insert("MALLOC_TRIM_THRESHOLD_".to_string(), "131072".to_string());
                env_vars.insert("MALLOC_TOP_PAD_".to_string(), "65536".to_string());
                if let Some(c) = cpu_cores {
                    env_vars.insert("TOKIO_WORKER_THREADS".to_string(), c.max(1).to_string());
                }

                pros_cons.push(format!(
                    "PRO: Immediately returns buffers >= {mmap_kb}KB via munmap() and caps arena multiplication (ideal when RAM is capped{}).",
                    ram.map(|r| format!(" around {r:.0}MB")).unwrap_or_default()
                ));
                pros_cons.push(
                    "CON: Adds mmap()/munmap()/sbrk() kernel syscalls, page-zeroing cost, TLB shootdowns, and 2-arena lock contention under heavy multi-core load.".to_string(),
                );

                trade_offs.push(format!(
                    "MALLOC_MMAP_THRESHOLD_={mmap_bytes} forces allocations >= {mmap_kb}KB via direct mmap()/munmap(), preventing heap retention at the cost of higher syscall frequency."
                ));
                trade_offs.push(
                    "MALLOC_TRIM_THRESHOLD_=131072 & MALLOC_TOP_PAD_=65536 auto-trim top heap pages via sbrk(-N), adding mild CPU churn under fluctuating allocations.".to_string(),
                );
                if is_public {
                    recommendations.push(
                        "PUBLIC REPO GUARD: Do NOT bake these into Dockerfile or main.rs! Document them strictly as opt-in `docker run -e` overrides so downstream users keep native defaults.".to_string(),
                    );
                } else {
                    recommendations.push(
                        "Pass these as opt-in deploy-time env (`docker run -e` / K8s manifest) rather than hardcoding in Dockerfile.".to_string(),
                    );
                }
                if is_shared {
                    recommendations.push(
                        "Shared host noted: also bound in-memory caches (Moka max_capacity / max_weighted_capacity) so co-located services (Redis/DB) do not hit OOM.".to_string(),
                    );
                }
                recommendations.push(
                    "Trailing underscores on MALLOC_MMAP_THRESHOLD_, MALLOC_TRIM_THRESHOLD_, and MALLOC_TOP_PAD_ are mandatory for glibc.".to_string(),
                );
            }
            "high_throughput" | "max_qps" | "latency" => {
                allocator_type = "glibc (native defaults)".to_string();
                // Preserve native defaults: do NOT force MALLOC_ARENA_MAX=2 or TOKIO_WORKER_THREADS=2
                pros_cons.push(
                    "PRO: Preserves full multi-core Tokio scaling (available_parallelism()), per-thread arena concurrency, and zero forced mmap/munmap syscall overhead.".to_string(),
                );
                pros_cons.push(
                    "CON: Unbounded glibc arenas (up to 8 * cores) can retain fragmented RSS after traffic spikes on long-running services.".to_string(),
                );
                trade_offs.push(
                    "Leaving MALLOC_* and TOKIO_WORKER_THREADS unset avoids throttling public/multi-core deployments and prevents p99 tail-latency regressions.".to_string(),
                );
                recommendations.push(
                    "Keep Dockerfile and main.rs free of hardcoded MALLOC_* and TOKIO_WORKER_THREADS overrides.".to_string(),
                );
                recommendations.push(
                    "If sustained load profiling reveals glibc RSS fragmentation, prefer switching to `tikv-jemallocator` (`dirty_decay_ms:1000,background_thread:true`) instead of throttling glibc with low mmap thresholds or per-request `malloc_trim(0)`.".to_string(),
                );
            }
            "jemalloc" | "jemalloc_profile" => {
                allocator_type = "jemalloc".to_string();
                env_vars.insert(
                    "MALLOC_CONF".to_string(),
                    "background_thread:true,dirty_decay_ms:1000,muzzy_decay_ms:1000".to_string(),
                );
                if let Some(c) = cpu_cores {
                    env_vars.insert("TOKIO_WORKER_THREADS".to_string(), c.max(1).to_string());
                }

                pros_cons.push(
                    "PRO: Asynchronous background_thread purges dirty pages every 1s with low lock contention—best balance for busy services that still need bounded RSS.".to_string(),
                );
                pros_cons.push(
                    "CON: Adds C/build dependency (`tikv-jemallocator`), slightly larger binary, and requires testing against musl/cross-compile toolchains.".to_string(),
                );
                trade_offs.push(
                    "dirty_decay_ms:1000 returns unused pages faster than jemalloc's 10000ms default without blocking worker threads.".to_string(),
                );
                recommendations.push(
                    "Requires `tikv-jemallocator` as `#[global_allocator]` in Rust; add `prof:true,prof_active:false` for on-demand heap dumps.".to_string(),
                );
            }
            _ => {
                // "ask_first" / "balanced" / "k8s_quota" / unspecified: surface multi-dimensional questions & choices!
                allocator_type =
                    "undecided (ask user & preserve native defaults first)".to_string();
                diagnostic_questions.extend([
                    "1. Repo scope & blast radius: Is this a public OSS repo / published image (`ghcr.io`, `crates.io`) or a private single-tenant deploy?".to_string(),
                    "2. Hardware & cgroup topology: What are the host/container vCPU & RAM limits, and is the host shared with Redis/DB/other services?".to_string(),
                    "3. SLA priority: Is the priority p99 tail latency / max throughput, strict RSS ceiling, or minimal binary size?".to_string(),
                    "4. Workload & payload shape: Steady vs spiky traffic, large HTML/DOM blobs vs small JSON, short-lived HTTP vs long-lived streams/daemons?".to_string(),
                    "5. Libc target: glibc (`debian:bookworm-slim`) vs static `musl` (Alpine/Koburi)?".to_string(),
                ]);
                pros_cons.push("Option A (Native Defaults — High Traffic / Public OSS / Multi-Core): Zero regression risk and max throughput, at the cost of higher potential glibc arena RSS under churn.".to_string());
                pros_cons.push("Option B (Opt-In `docker run -e` Tight-RSS Bundle — Private / Small RAM VPS): Tight RSS via `MALLOC_ARENA_MAX=2`, `MALLOC_MMAP_THRESHOLD_=131072`, `MALLOC_TRIM_THRESHOLD_=131072`, `MALLOC_TOP_PAD_=65536`, at the cost of extra kernel syscalls & arena lock contention under load.".to_string());
                pros_cons.push("Option C (`tikv-jemallocator`): Bounded RSS + high multi-core throughput via async purge thread, at the cost of an extra native allocator dependency.".to_string());
                recommendations.push(
                    "Ask the user the diagnostic questions above and present Options A/B/C before injecting any allocator or Tokio environment overrides.".to_string(),
                );
            }
        }
    }

    let dockerfile_snippet = if env_vars.is_empty() {
        "# Native Tokio & glibc defaults preserved (no hardcoded ENV overrides).\n# If user opts into tight-RSS tuning, pass via `docker run -e`.".to_string()
    } else {
        let mut lines = vec![
            "# --- Opt-In Deploy-Time Flags (Pass via `docker run -e`, keep Dockerfile neutral for public repos) ---".to_string(),
        ];
        for (k, v) in &env_vars {
            lines.push(format!("-e {k}={v} \\"));
        }
        lines.join("\n")
    };

    let k8s_env_snippet = if env_vars.is_empty() {
        "        # Native defaults preserved (no allocator or worker_threads overrides injected)"
            .to_string()
    } else {
        let mut lines = vec![
            "        # Opt-In Allocator & Concurrency Environment Tuning".to_string(),
            "        env:".to_string(),
        ];
        for (k, v) in &env_vars {
            lines.push(format!("        - name: {k}"));
            lines.push(format!("          value: \"{v}\""));
        }
        lines.join("\n")
    };

    AllocatorTuningReport {
        profile: clean_profile,
        allocator_type,
        env_vars,
        dockerfile_snippet,
        k8s_env_snippet,
        diagnostic_questions,
        pros_cons,
        trade_offs,
        recommendations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ask_first_default_preserves_native_and_asks_questions() {
        let report = tune_allocator_env("ask_first", None, None, None, None, None, Some(true));
        assert!(report.env_vars.is_empty());
        assert!(!report.diagnostic_questions.is_empty());
        assert!(report.pros_cons.len() >= 3);
    }

    #[test]
    fn test_high_throughput_leaves_env_empty() {
        let report = tune_allocator_env(
            "high_throughput",
            None,
            Some(4096.0),
            None,
            None,
            None,
            Some(true),
        );
        assert!(report.env_vars.is_empty());
        assert!(report.pros_cons.iter().any(|p| p.contains("PRO:")));
    }

    #[test]
    fn test_strict_rss_tuning() {
        let report = tune_allocator_env(
            "strict_rss",
            Some(2),
            Some(64.0),
            Some(64),
            None,
            Some(true),
            Some(false),
        );
        assert_eq!(
            report.env_vars.get("MALLOC_ARENA_MAX"),
            Some(&"2".to_string())
        );
        assert_eq!(
            report.env_vars.get("TOKIO_WORKER_THREADS"),
            Some(&"2".to_string())
        );
        assert_eq!(
            report.env_vars.get("MALLOC_MMAP_THRESHOLD_"),
            Some(&"65536".to_string())
        );
        assert_eq!(
            report.env_vars.get("MALLOC_TRIM_THRESHOLD_"),
            Some(&"131072".to_string())
        );
        assert_eq!(
            report.env_vars.get("MALLOC_TOP_PAD_"),
            Some(&"65536".to_string())
        );
        assert!(
            report
                .dockerfile_snippet
                .contains("-e MALLOC_MMAP_THRESHOLD_=65536")
        );
    }

    #[test]
    fn test_strict_rss_default_128kb_and_no_forced_threads() {
        let report = tune_allocator_env(
            "strict_rss",
            None,
            Some(256.0),
            None,
            None,
            None,
            Some(true),
        );
        assert_eq!(
            report.env_vars.get("MALLOC_MMAP_THRESHOLD_"),
            Some(&"131072".to_string())
        );
        assert!(!report.env_vars.contains_key("TOKIO_WORKER_THREADS"));
        assert!(
            report
                .recommendations
                .iter()
                .any(|r| r.contains("PUBLIC REPO GUARD"))
        );
    }

    #[test]
    fn test_jemalloc_tuning() {
        let report = tune_allocator_env("jemalloc", Some(4), None, None, None, None, None);
        assert_eq!(report.allocator_type, "jemalloc");
        assert!(report.env_vars.contains_key("MALLOC_CONF"));
        assert!(report.dockerfile_snippet.contains("dirty_decay_ms:1000"));
    }
}
