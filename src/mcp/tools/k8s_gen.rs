use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct K8sManifestReport {
    pub service_name: String,
    pub workload_kind: String,
    pub qos_class: String,
    pub manifest_yaml: String,
    pub security_hardened: bool,
    pub safeguards_explained: Vec<String>,
}

pub fn generate_k8s_manifest(
    service_name: &str,
    ram_limit_mb: usize,
    cpu_limit: &str,
    tokio_worker_threads: Option<usize>,
    container_port: u16,
    workload_kind: Option<&str>,
    health_path: Option<&str>,
) -> K8sManifestReport {
    let clean_service = if service_name.trim().is_empty() {
        "rust-service"
    } else {
        service_name.trim()
    };

    let kind = match workload_kind
        .unwrap_or("http")
        .trim()
        .to_lowercase()
        .as_str()
    {
        "worker" | "consumer" | "queue" => "worker",
        _ => "http",
    };
    let clean_health_path = health_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("/health");

    let ram_mb = ram_limit_mb.max(32);
    let port = if container_port == 0 {
        8080
    } else {
        container_port
    };

    let tokio_env_block = match tokio_worker_threads {
        Some(n) => format!(
            "        # Explicit Tokio worker thread quota matching container CPU limit\n        - name: TOKIO_WORKER_THREADS\n          value: \"{}\"",
            n.max(1)
        ),
        None => "        # Native Tokio worker count (available_parallelism) preserved; uncomment only for fractional-CPU CFS pods:\n        # - name: TOKIO_WORKER_THREADS\n        #   value: \"2\"".to_string(),
    };

    let http_sections = if kind == "http" {
        format!(
            r#"        ports:
        - containerPort: {port}
          name: http
        lifecycle:
          # Sleep 3s so kube-proxy / Ingress deregisters endpoint before SIGTERM
          preStop:
            exec:
              command: ["/bin/sh", "-c", "sleep 3"]
        livenessProbe:
          httpGet:
            path: {clean_health_path}
            port: {port}
          initialDelaySeconds: 5
          periodSeconds: 10
          timeoutSeconds: 2
          failureThreshold: 3
        readinessProbe:
          httpGet:
            path: {clean_health_path}
            port: {port}
          initialDelaySeconds: 2
          periodSeconds: 5
          timeoutSeconds: 2
          failureThreshold: 2"#
        )
    } else {
        "        # Worker workload: no HTTP Service, Ingress preStop sleep, or HTTP probes emitted"
            .to_string()
    };

    let port_env = if kind == "http" {
        format!("        - name: PORT\n          value: \"{port}\"")
    } else {
        "        # Worker pod: no HTTP PORT required".to_string()
    };

    let service_yaml = if kind == "http" {
        format!(
            r#"---
apiVersion: v1
kind: Service
metadata:
  name: {clean_service}
spec:
  selector:
    app: {clean_service}
  ports:
  - protocol: TCP
    port: 80
    targetPort: {port}
"#
        )
    } else {
        String::new()
    };

    let manifest = format!(
        r#"apiVersion: apps/v1
kind: Deployment
metadata:
  name: {clean_service}
  labels:
    app: {clean_service}
spec:
  replicas: 2
  selector:
    matchLabels:
      app: {clean_service}
  template:
    metadata:
      labels:
        app: {clean_service}
    spec:
      securityContext:
        runAsNonRoot: true
        runAsUser: 10001
        runAsGroup: 10001
        fsGroup: 10001
      containers:
      - name: {clean_service}
        image: {clean_service}:latest
        imagePullPolicy: IfNotPresent
        securityContext:
          readOnlyRootFilesystem: true
          allowPrivilegeEscalation: false
          capabilities:
            drop:
            - ALL
{http_sections}
        resources:
          # GUARANTEED QOS: requests == limits to avoid noisy-neighbor eviction
          requests:
            cpu: "{cpu_limit}"
            memory: "{ram_mb}Mi"
          limits:
            cpu: "{cpu_limit}"
            memory: "{ram_mb}Mi"
        env:
{tokio_env_block}
        # Opt-in glibc arena bounding for strict-RAM pods (uncomment if multi-thread arena bloat occurs):
        # - name: MALLOC_ARENA_MAX
        #   value: "2"
        # Opt-in immediate munmap for transient payloads >= 128KB (trades syscall overhead for lower RSS):
        # - name: MALLOC_MMAP_THRESHOLD_
        #   value: "131072"
{port_env}
{service_yaml}"#
    );

    let tokio_note = match tokio_worker_threads {
        Some(n) => format!("Tokio Quota Clamping: TOKIO_WORKER_THREADS={} bounds worker pool to container CPU limits.", n.max(1)),
        None => "Runtime Defaults Preserved: TOKIO_WORKER_THREADS and MALLOC_* left as opt-in comments so native parallelism and heap reuse remain intact unless strict pod limits require clamping.".to_string(),
    };

    let mut safeguards = vec![
        "Guaranteed QoS: Memory requests strictly equal limits, granting the pod lowest eviction priority under cluster memory contention.".to_string(),
        tokio_note,
        "Least Privilege: Binary runs unprivileged (UID 10001) with 'readOnlyRootFilesystem: true' and dropped Linux capabilities.".to_string(),
    ];
    if kind == "http" {
        safeguards.push(format!(
            "HTTP Drainage & Probes: 'preStop: sleep 3' prevents 502 deploy races and probes target '{clean_health_path}' without querying external DBs."
        ));
    }

    K8sManifestReport {
        service_name: clean_service.to_string(),
        workload_kind: kind.to_string(),
        qos_class: "Guaranteed (requests == limits)".to_string(),
        manifest_yaml: manifest,
        security_hardened: true,
        safeguards_explained: safeguards,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generates_hardened_manifest() {
        let report = generate_k8s_manifest(
            "axum-api",
            128,
            "1",
            Some(2),
            8080,
            Some("http"),
            Some("/healthz"),
        );
        assert_eq!(report.service_name, "axum-api");
        assert!(report.manifest_yaml.contains("memory: \"128Mi\""));
        assert!(report.manifest_yaml.contains("TOKIO_WORKER_THREADS"));
        assert!(report.manifest_yaml.contains("sleep 3"));
        assert!(report.manifest_yaml.contains("path: /healthz"));
        assert!(report.manifest_yaml.contains("kind: Service"));
    }

    #[test]
    fn test_generates_worker_manifest_without_http_service() {
        let report =
            generate_k8s_manifest("queue-worker", 128, "1", None, 8080, Some("worker"), None);
        assert_eq!(report.workload_kind, "worker");
        assert!(!report.manifest_yaml.contains("kind: Service"));
        assert!(!report.manifest_yaml.contains("sleep 3"));
    }
}
