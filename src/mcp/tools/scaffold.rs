use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize)]
pub struct ScaffoldResult {
    pub archetype: String,
    pub description: String,
    pub files: HashMap<String, String>,
    pub setup_instructions: Vec<String>,
}

pub fn scaffold_archetype(archetype: &str) -> ScaffoldResult {
    let lower = archetype.to_lowercase();
    match lower.as_str() {
        "koburi" | "koburi_daemon" | "minimal" => scaffold_koburi(),
        "zero_copy" | "zero_copy_pipeline" => scaffold_zero_copy(),
        _ => scaffold_axum(), // Default to Axum 0.8 Reference Gateway
    }
}

fn scaffold_koburi() -> ScaffoldResult {
    let mut files = HashMap::new();

    files.insert(
        "Cargo.toml".to_string(),
        r#"[package]
name = "koburi-daemon"
version = "0.1.0"
edition = "2024"

[dependencies]
# Zero runtime dependencies - std only!

[profile.release]
opt-level = "z"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
"#
        .to_string(),
    );

    files.insert(
        "src/main.rs".to_string(),
        r#"#![cfg_attr(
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

use std::io::{Read, Write};
use std::net::TcpListener;

fn main() -> std::io::Result<()> {
    // The Koburi Pattern: Zero-async, zero-dependency, sub-megabyte daemon
    let listener = TcpListener::bind("127.0.0.1:8080")?;
    println!("⚡ Koburi daemon listening on http://127.0.0.1:8080 (<1MB RSS)");

    let response = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 13\r\nConnection: close\r\n\r\nHello, Koburi";

    for mut socket in listener.incoming().flatten() {
        let mut buf = [0u8; 512];
        // Best-effort single-connection request read + write on ephemeral minimal stream
        if socket.read(&mut buf).is_ok() {
            let _ = socket.write_all(response);
            let _ = socket.flush();
        }
    }

    Ok(())
}
"#
        .to_string(),
    );

    ScaffoldResult {
        archetype: "koburi_daemon".to_string(),
        description: "Minimalist zero-async std-only daemon achieving sub-1MB idle RSS with musl static linking".to_string(),
        files,
        setup_instructions: vec![
            "Build with static musl: cargo build --release --target x86_64-unknown-linux-musl".to_string(),
            "Strip binary: strip target/x86_64-unknown-linux-musl/release/koburi-daemon".to_string(),
            "Run binary: ./target/x86_64-unknown-linux-musl/release/koburi-daemon".to_string(),
        ],
    }
}

fn scaffold_axum() -> ScaffoldResult {
    let mut files = HashMap::new();

    files.insert(
        "Cargo.toml".to_string(),
        r#"[package]
name = "axum-gateway"
version = "0.1.0"
edition = "2024"

[dependencies]
axum = "0.8"
tokio = { version = "1.40", features = ["full"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"

[profile.release]
opt-level = 3
lto = "thin" # Use "fat" for maximum binary size reduction at slower link times
codegen-units = 1
panic = "abort"
strip = true
"#
        .to_string(),
    );

    files.insert(
        "src/main.rs".to_string(),
        r#"#![cfg_attr(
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

use axum::{
    routing::get,
    response::IntoResponse,
    Json,
    Router,
};
use serde::Serialize;
use std::net::SocketAddr;
use tokio::net::TcpListener;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

#[derive(Serialize)]
struct SummaryResponse {
    version: &'static str,
    rss_bounded: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Router::new()
        .route("/health", get(health_handler))
        .route("/api/v1/summary", get(summary_handler));

    let addr = SocketAddr::from(([0, 0, 0, 0], 8080));
    let listener = TcpListener::bind(addr).await?;
    println!("🚀 Axum 0.8 gateway listening on {}", addr);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn health_handler() -> impl IntoResponse {
    Json(HealthResponse {
        status: "healthy",
        service: "axum-gateway",
    })
}

async fn summary_handler() -> impl IntoResponse {
    Json(SummaryResponse {
        version: "1.0.0",
        rss_bounded: true,
    })
}

async fn shutdown_signal() {
    match tokio::signal::ctrl_c().await {
        Ok(()) => println!("Shutdown signal received. Draining connections..."),
        Err(err) => println!("Signal listener exited early ({err}); draining connections..."),
    }
}
"#
        .to_string(),
    );

    ScaffoldResult {
        archetype: "axum_gateway".to_string(),
        description: "Production Axum 0.8 backend gateway with graceful shutdown and bounded memory configuration".to_string(),
        files,
        setup_instructions: vec![
            "Build release binary: cargo build --release".to_string(),
            "Run service: cargo run --release".to_string(),
            "Verify health endpoint: curl http://localhost:8080/health".to_string(),
        ],
    }
}

fn scaffold_zero_copy() -> ScaffoldResult {
    let mut files = HashMap::new();

    files.insert(
        "Cargo.toml".to_string(),
        r#"[package]
name = "zero-copy-pipeline"
version = "0.1.0"
edition = "2024"

[dependencies]
rkyv = { version = "0.8", default-features = false, features = ["std", "alloc"] }
zerocopy = { version = "0.8", features = ["derive"] }
memmap2 = "0.9"

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
"#
        .to_string(),
    );

    files.insert(
        "src/main.rs".to_string(),
        r#"#![cfg_attr(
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

use memmap2::Mmap;
use std::fs::File;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, NetworkEndian, U32, U64};

#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Debug, Clone, Copy)]
#[repr(C, packed)]
pub struct PacketHeader {
    pub magic: [u8; 4],
    pub sequence_id: U64<NetworkEndian>,
    pub payload_len: U32<NetworkEndian>,
}

fn main() -> std::io::Result<()> {
    println!("⚡ Zero-Copy pipeline loaded with zerocopy and memmap2");
    Ok(())
}
"#
        .to_string(),
    );

    ScaffoldResult {
        archetype: "zero_copy_pipeline".to_string(),
        description:
            "Zero-copy and zero-allocation binary pipeline with rkyv, zerocopy, and memmap2"
                .to_string(),
        files,
        setup_instructions: vec![
            "Compile release binary: cargo build --release".to_string(),
            "Run pipeline: cargo run --release".to_string(),
        ],
    }
}
