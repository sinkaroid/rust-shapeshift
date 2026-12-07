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

use serde::Serialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio, exit};

#[derive(Serialize)]
struct GitRepo {
    #[serde(rename = "type")]
    kind: &'static str,
    url: &'static str,
}

#[derive(Serialize)]
struct PlatformPackageJson {
    name: String,
    version: String,
    description: String,
    main: String,
    bin: BTreeMap<&'static str, String>,
    files: [&'static str; 1],
    os: [String; 1],
    cpu: [String; 1],
    repository: GitRepo,
    license: &'static str,
}

fn prepare_platform(
    platform: &str,
    arch: &str,
    version: &str,
    binary_path: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let is_windows = platform == "win32";
    let binary_name = if is_windows {
        "rust-shapeshift.exe"
    } else {
        "rust-shapeshift"
    };
    let package_name = format!("@sinkaroid/rust-shapeshift-{platform}-{arch}");
    let target_dir = Path::new("npm").join(format!("{platform}-{arch}"));
    let bin_dir = target_dir.join("bin");

    fs::create_dir_all(&bin_dir)?;
    let dest_bin = bin_dir.join(binary_name);
    fs::copy(binary_path, &dest_bin)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&dest_bin)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&dest_bin, perms)?;
    }

    let mut bin = BTreeMap::new();
    bin.insert("rust-shapeshift", format!("bin/{binary_name}"));
    let pkg_json = PlatformPackageJson {
        name: package_name.clone(),
        version: version.to_string(),
        description: format!("Native rust-shapeshift binary for {platform}-{arch}"),
        main: format!("bin/{binary_name}"),
        bin,
        files: ["bin"],
        os: [platform.to_string()],
        cpu: [arch.to_string()],
        repository: GitRepo {
            kind: "git",
            url: "git+https://github.com/sinkaroid/rust-shapeshift.git",
        },
        license: "GPL-3.0-only",
    };

    fs::write(
        target_dir.join("package.json"),
        serde_json::to_string_pretty(&pkg_json)? + "\n",
    )?;

    fs::write(
        target_dir.join("README.md"),
        format!("# {package_name}\n\nPrebuilt binary of rust-shapeshift for {platform}-{arch}.\n"),
    )?;

    println!("✅ Prepared platform package in {}", target_dir.display());
    Ok(())
}

fn update_deps(version: &str) -> Result<(), Box<dyn std::error::Error>> {
    let pkg_path = Path::new("package.json");
    let content = fs::read_to_string(pkg_path)?;
    let mut pkg: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&content)?;

    pkg.insert(
        "version".to_string(),
        serde_json::Value::String(version.to_string()),
    );
    let optional_deps: BTreeMap<&'static str, &str> = [
        ("@sinkaroid/rust-shapeshift-linux-x64", version),
        ("@sinkaroid/rust-shapeshift-linux-arm64", version),
        ("@sinkaroid/rust-shapeshift-darwin-x64", version),
        ("@sinkaroid/rust-shapeshift-darwin-arm64", version),
        ("@sinkaroid/rust-shapeshift-win32-x64", version),
    ]
    .into_iter()
    .collect();
    pkg.insert(
        "optionalDependencies".to_string(),
        serde_json::to_value(optional_deps)?,
    );

    fs::write(pkg_path, serde_json::to_string_pretty(&pkg)? + "\n")?;
    println!("✅ Updated package.json version to {version} with optionalDependencies.");
    Ok(())
}

fn publish(pkg_dir: &str, registry_url: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let target_path = Path::new(pkg_dir);
    let pkg_content = fs::read_to_string(target_path.join("package.json"))?;
    let pkg: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&pkg_content)?;

    let name = pkg
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or("Missing package name")?;
    let version = pkg
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or("Missing package version")?;
    let target_pkg = format!("{name}@{version}");
    let registry_label = registry_url.unwrap_or("npm");

    println!("Checking if {target_pkg} is already published on {registry_label}...");

    let npm_cmd_name = if cfg!(windows) { "npm.cmd" } else { "npm" };

    let mut check_cmd = Command::new(npm_cmd_name);
    check_cmd.args(["view", &target_pkg, "version", "--json"]);
    if let Some(reg) = registry_url {
        check_cmd.args(["--registry", reg]);
    }

    if let Ok(output) = check_cmd.output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains(version) {
            println!("⏩ {target_pkg} is already published on {registry_label}. Skipping.");
            return Ok(());
        }
    }

    println!("🚀 Publishing {target_pkg} to {registry_label}...");
    let mut pub_cmd = Command::new(npm_cmd_name);
    pub_cmd.args(["publish", "--access", "public"]);
    if let Some(reg) = registry_url {
        pub_cmd.args(["--registry", reg]);
    }
    pub_cmd.current_dir(target_path);
    pub_cmd.stdin(Stdio::inherit());
    pub_cmd.stdout(Stdio::inherit());
    pub_cmd.stderr(Stdio::inherit());

    let status = pub_cmd.status()?;
    if !status.success() {
        eprintln!("❌ Failed to publish {target_pkg} to {registry_label}");
        exit(1);
    }

    println!("✅ Successfully published {target_pkg} to {registry_label}");
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let command = args.get(1).map(|s| s.as_str()).unwrap_or("");

    let result = match command {
        "prepare-platform" => {
            if let [_, _, platform, arch, version, binary_path, ..] = args.as_slice() {
                prepare_platform(platform, arch, version, binary_path)
            } else {
                eprintln!(
                    "Usage: cargo xtask prepare-platform <platform> <arch> <version> <binary_path>"
                );
                exit(1);
            }
        }
        "update-deps" => {
            if let Some(version) = args.get(2) {
                update_deps(version)
            } else {
                eprintln!("Usage: cargo xtask update-deps <version>");
                exit(1);
            }
        }
        "publish" => {
            if let Some(pkg_dir) = args.get(2) {
                let reg = args.get(3).map(String::as_str);
                publish(pkg_dir, reg)
            } else {
                eprintln!("Usage: cargo xtask publish <pkg_dir> [registry_url]");
                exit(1);
            }
        }
        "--help" | "-h" | "help" => {
            println!("Cargo xtask - Automation tasks for rust-shapeshift");
            println!("\nUsage:");
            println!("  cargo xtask prepare-platform <platform> <arch> <version> <binary_path>");
            println!("  cargo xtask update-deps <version>");
            println!("  cargo xtask publish <pkg_dir> [registry_url]");
            exit(0);
        }
        _ => {
            eprintln!("Unknown command: {command}");
            eprintln!("Available commands: prepare-platform, update-deps, publish");
            exit(1);
        }
    };

    if let Err(e) = result {
        eprintln!("❌ Error: {e}");
        exit(1);
    }
}
