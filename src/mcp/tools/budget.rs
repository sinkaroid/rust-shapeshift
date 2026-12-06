use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct HardwareBudgetReport {
    pub target_ram_mb: f64,
    pub shared_host_reserve_mb: f64,
    pub allocator: String,
    pub target_concurrency: usize,
    pub service_type: String,
    pub baseline_runtime_rss_mb: f64,
    pub available_memory_mb: f64,
    pub max_safe_buffer_per_conn_kb: f64,
    pub recommended_buffer_kb: f64,
    pub oom_risk_level: String,
    pub max_sustainable_concurrency: usize,
    pub recommendations: Vec<String>,
}

pub fn calculate_hardware_budget(
    ram_mb: f64,
    target_concurrency: usize,
    service_type: &str,
    shared_host_reserve_mb: Option<f64>,
    allocator: Option<&str>,
) -> HardwareBudgetReport {
    let service_lower = service_type.to_lowercase();
    let reserve_mb = shared_host_reserve_mb.unwrap_or(0.0).max(0.0);
    let alloc_lower = allocator.unwrap_or("glibc").trim().to_lowercase();

    let baseline_rss = if service_lower == "koburi" || service_lower == "minimal" {
        1.0
    } else if alloc_lower == "jemalloc" {
        24.0
    } else {
        20.0
    };

    let available_mb = (ram_mb - reserve_mb - baseline_rss).max(1.0);

    let max_safe_per_conn_kb = if target_concurrency > 0 {
        (available_mb * 1024.0) / (target_concurrency as f64)
    } else {
        1024.0
    };

    let recommended_buffer_kb = match service_lower.as_str() {
        "websocket" | "ws" => 4.0,
        "grpc" => 16.0,
        "rest" | "api" => 8.0,
        _ => 4.0,
    };

    let max_sustainable = ((available_mb * 1024.0) / (recommended_buffer_kb + 2.0)) as usize;

    let oom_risk = if max_safe_per_conn_kb < recommended_buffer_kb {
        "CRITICAL (OOMKilled Exit 137 Expected under load)".to_string()
    } else if max_safe_per_conn_kb < (recommended_buffer_kb * 1.5) {
        "MEDIUM (High risk of memory spike during burst traffic)".to_string()
    } else {
        "LOW (Stable within RSS ceiling)".to_string()
    };

    let mut recommendations = Vec::new();
    if oom_risk.starts_with("CRITICAL") {
        recommendations.push(format!(
            "Target concurrency ({}) exceeds safe memory limit for {:.0}MB effective RAM. Cap concurrent sockets to max {} or tune WebSocketConfig max_message_size(4096).",
            target_concurrency, available_mb, max_sustainable
        ));
        recommendations.push(
            "Because RAM headroom is CRITICAL, discuss opt-in deploy-time allocator containment (`docker run -e MALLOC_ARENA_MAX=2`, `MALLOC_MMAP_THRESHOLD_=131072`) or Koburi/jemalloc with the user—never hardcode in public repo defaults.".to_string(),
        );
    } else if oom_risk.starts_with("MEDIUM") {
        recommendations.push(format!(
            "Tight headroom: {:.1} KB available per connection (recommended: {} KB). Bound in-memory caches (Moka max_capacity/weight) before adding allocator throttling.",
            max_safe_per_conn_kb, recommended_buffer_kb as usize
        ));
    } else {
        recommendations.push(format!(
            "Memory headroom is healthy ({:.0} KB available per connection vs {} KB recommended). Keep native Tokio & glibc defaults; avoid throttling allocators unnecessarily.",
            max_safe_per_conn_kb, recommended_buffer_kb as usize
        ));
    }

    if reserve_mb > 0.0 {
        recommendations.push(format!(
            "Accounted for {reserve_mb:.0}MB reserved for co-located host services (e.g. Redis/DB)."
        ));
    }

    HardwareBudgetReport {
        target_ram_mb: ram_mb,
        shared_host_reserve_mb: reserve_mb,
        allocator: alloc_lower,
        target_concurrency,
        service_type: service_type.to_string(),
        baseline_runtime_rss_mb: baseline_rss,
        available_memory_mb: available_mb,
        max_safe_buffer_per_conn_kb: (max_safe_per_conn_kb * 10.0).round() / 10.0,
        recommended_buffer_kb,
        oom_risk_level: oom_risk,
        max_sustainable_concurrency: max_sustainable,
        recommendations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hardware_budget_critical_risk() {
        let report = calculate_hardware_budget(64.0, 50_000, "websocket", None, None);
        assert!(report.oom_risk_level.contains("CRITICAL"));
        assert!(report.max_safe_buffer_per_conn_kb < report.recommended_buffer_kb);
    }

    #[test]
    fn test_hardware_budget_healthy_keeps_native_defaults() {
        let report = calculate_hardware_budget(512.0, 1_000, "rest", None, None);
        assert!(report.oom_risk_level.contains("LOW"));
        assert!(
            report
                .recommendations
                .iter()
                .any(|r| r.contains("Keep native Tokio & glibc defaults"))
        );
    }

    #[test]
    fn test_hardware_budget_shared_host_reserve() {
        let report =
            calculate_hardware_budget(256.0, 20_000, "websocket", Some(128.0), Some("jemalloc"));
        assert!(report.available_memory_mb <= 105.0);
        assert!(
            report
                .recommendations
                .iter()
                .any(|r| r.contains("128MB reserved"))
        );
    }
}
