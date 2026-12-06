use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct HardenedDockerManifest {
    pub binary_name: String,
    pub dockerfile_content: String,
    pub dockerignore_content: String,
    pub estimated_image_size_mb: usize,
    pub glibc_arena_setting: String,
    pub c_abi_guarantees: String,
    pub deployment_checklist: Vec<String>,
}

pub fn generate_hardened_docker(
    binary_name: &str,
    enable_tls: bool,
    glibc_arena_max: Option<usize>,
) -> HardenedDockerManifest {
    let clean_binary = if binary_name.trim().is_empty() {
        "service_app"
    } else {
        binary_name.trim()
    };

    let tls_pkgs = if enable_tls {
        "ca-certificates libssl3"
    } else {
        ""
    };

    let arena_block = match glibc_arena_max {
        Some(n) => format!(
            "# Explicit glibc arena override requested\nENV MALLOC_ARENA_MAX={n}"
        ),
        None => "# Native Tokio & glibc defaults preserved. Pass opt-in tuning via `docker run -e` ONLY for tight-RSS/low-consume containers:\n# -e MALLOC_ARENA_MAX=2 -e MALLOC_MMAP_THRESHOLD_=131072 -e MALLOC_TRIM_THRESHOLD_=131072 -e MALLOC_TOP_PAD_=65536 -e TOKIO_WORKER_THREADS=2".to_string(),
    };

    let arena_summary = match glibc_arena_max {
        Some(n) => format!("MALLOC_ARENA_MAX={n} (explicit override)"),
        None => "Native glibc defaults (opt-in via `docker run -e MALLOC_ARENA_MAX=2`)".to_string(),
    };

    let dockerfile = format!(
        r#"# ------------------------------------------------------------------------------
# Stage 1: Deterministic Build Stage
# ------------------------------------------------------------------------------
FROM rust:1.96-slim-bookworm AS builder

WORKDIR /usr/src/app

# Install build dependencies
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    binutils \
    && rm -rf /var/lib/apt/lists/*

# Cache dependency layer
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {{}}" > src/main.rs
RUN cargo build --release && rm -rf src

# Copy real source code and build final stripped binary
COPY src ./src
# Touch main.rs to force rebuild over cached dummy binary
RUN touch src/main.rs && cargo build --release
RUN strip target/release/{clean_binary}

# ------------------------------------------------------------------------------
# Stage 2: Hardened, Non-Root Minimal Runtime (<65MB)
# ------------------------------------------------------------------------------
FROM debian:bookworm-slim AS runner

# Match C-ABI runtime libraries
RUN apt-get update && apt-get install -y --no-install-recommends \
    {tls_pkgs} \
    && rm -rf /var/lib/apt/lists/*

# Create unprivileged non-root user (Principle of Least Privilege)
RUN groupadd -g 10001 appgroup && \
    useradd -u 10001 -g appgroup -s /sbin/nologin -M appuser

WORKDIR /app

# Copy strictly the stripped binary
COPY --from=builder --chown=appuser:appgroup /usr/src/app/target/release/{clean_binary} /app/{clean_binary}

{arena_block}
ENV PORT=8080

USER appuser:appgroup

EXPOSE 8080

ENTRYPOINT ["/app/{clean_binary}"]
"#
    );

    let dockerignore = r#"target/
.git/
.gitignore
.agents/
.gemini/
*.md
tests/
fixtures/
benches/
Dockerfile*
node_modules/
.env*
"#
    .to_string();

    let checklist = vec![
        "C-ABI Parity: Builder ('rust:1.96-slim-bookworm') and Runner ('debian:bookworm-slim') both use glibc 2.36+, preventing ABI symbol mismatches.".to_string(),
        format!("Runtime & Allocator Policy: {arena_summary}. Avoids throttling multi-core hosts or forcing mmap syscall churn by default."),
        "Non-Root Execution: Container runs under unprivileged UID 10001 with no interactive shell access (/sbin/nologin).".to_string(),
        "Artifact Slimming: The binary is stripped via 'strip', removing all debug symbols and reducing image size to under 65MB.".to_string(),
        "Context Hygiene: Strict .dockerignore prevents leaking .git, target/, or local credentials into the Docker daemon.".to_string(),
    ];

    HardenedDockerManifest {
        binary_name: clean_binary.to_string(),
        dockerfile_content: dockerfile,
        dockerignore_content: dockerignore,
        estimated_image_size_mb: 58,
        glibc_arena_setting: arena_summary,
        c_abi_guarantees: "Debian 12 Bookworm libc6 ABI lock (Builder & Runner identical)"
            .to_string(),
        deployment_checklist: checklist,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generates_hardened_dockerfile() {
        let manifest = generate_hardened_docker("axum_gateway", true, None);
        assert_eq!(manifest.binary_name, "axum_gateway");
        assert!(
            !manifest
                .dockerfile_content
                .contains("\nENV MALLOC_ARENA_MAX=")
        );
        assert!(manifest.dockerfile_content.contains("docker run -e"));
        assert!(
            manifest
                .dockerfile_content
                .contains("FROM rust:1.96-slim-bookworm AS builder")
        );
        assert!(
            manifest
                .dockerfile_content
                .contains("FROM debian:bookworm-slim AS runner")
        );
        assert!(
            manifest
                .dockerfile_content
                .contains("strip target/release/axum_gateway")
        );
        assert!(
            manifest
                .dockerfile_content
                .contains("USER appuser:appgroup")
        );
        assert!(manifest.dockerignore_content.contains("target/"));
    }

    #[test]
    fn test_generates_hardened_dockerfile_with_explicit_arena() {
        let manifest = generate_hardened_docker("axum_gateway", true, Some(2));
        assert!(
            manifest
                .dockerfile_content
                .contains("\nENV MALLOC_ARENA_MAX=2")
        );
    }
}
