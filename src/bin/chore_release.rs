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

use std::fs;
use std::path::Path;
use std::process;

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemverParts {
    major: u32,
    minor: u32,
    patch: u32,
    suffix: String,
}

impl SemverParts {
    fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let (core, suffix) = match trimmed.split_once('-') {
            Some((c, rest)) => (c, format!("-{rest}")),
            None => (trimmed, String::new()),
        };

        let mut parts = core.split('.');
        let major = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("Invalid major version in '{trimmed}'"))?;
        let minor = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("Invalid minor version in '{trimmed}'"))?;
        let patch = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("Invalid patch version in '{trimmed}'"))?;

        if parts.next().is_some() {
            return Err(format!("Unexpected extra version segment in '{trimmed}'"));
        }

        Ok(Self {
            major,
            minor,
            patch,
            suffix,
        })
    }

    fn bump_patch(&self) -> Self {
        let mut major = self.major;
        let mut minor = self.minor;
        let mut patch = self.patch + 1;

        if patch > 99 {
            patch = 0;
            minor += 1;
            if minor > 99 {
                minor = 0;
                major += 1;
            }
        }

        Self {
            major,
            minor,
            patch,
            suffix: self.suffix.clone(),
        }
    }

    fn format(&self) -> String {
        format!(
            "{}.{}.{}{}",
            self.major, self.minor, self.patch, self.suffix
        )
    }
}

fn extract_cargo_toml_version(toml: &str) -> Result<String, String> {
    let mut in_package = false;
    for line in toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package && let Some(rest) = trimmed.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(after_eq) = rest.strip_prefix('=') {
                let val = after_eq.trim().trim_matches('"');
                if !val.is_empty() {
                    return Ok(val.to_owned());
                }
            }
        }
    }
    Err("Could not find [package] version in Cargo.toml".to_owned())
}

fn join_preserving_line_endings(original: &str, lines: &[String]) -> String {
    let newline = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let trailing_newline = original.ends_with('\n');
    let mut joined = lines.join(newline);
    if trailing_newline {
        joined.push_str(newline);
    }
    joined
}

fn replace_once_in_section(
    content: &str,
    section_header: &str,
    match_line: &str,
    old_val: &str,
    new_val: &str,
    file_label: &str,
) -> Result<String, String> {
    let mut in_section = false;
    let mut replaced = false;
    let mut out = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == section_header;
        }
        if in_section
            && !replaced
            && trimmed == match_line
            && let Some((prefix, rest)) = line.split_once(old_val)
        {
            out.push(format!("{prefix}{new_val}{rest}"));
            replaced = true;
            continue;
        }
        out.push(line.to_owned());
    }

    if !replaced {
        return Err(format!(
            "Failed to find '{match_line}' under {section_header} in {file_label}"
        ));
    }

    Ok(join_preserving_line_endings(content, &out))
}

fn update_cargo_lock(content: &str, old_ver: &str, new_ver: &str) -> Result<String, String> {
    let mut in_pkg = false;
    let mut is_target_pkg = false;
    let mut replaced = false;
    let expected_ver_line = format!(r#"version = "{old_ver}""#);
    let mut out = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[[package]]" {
            in_pkg = true;
            is_target_pkg = false;
        } else if trimmed.starts_with('[') {
            in_pkg = false;
            is_target_pkg = false;
        } else if in_pkg && trimmed == r#"name = "rust-shapeshift""# {
            is_target_pkg = true;
        } else if in_pkg
            && is_target_pkg
            && !replaced
            && trimmed == expected_ver_line
            && let Some((prefix, rest)) = line.split_once(old_ver)
        {
            out.push(format!("{prefix}{new_ver}{rest}"));
            replaced = true;
            continue;
        }
        out.push(line.to_owned());
    }

    if !replaced {
        return Err("Failed to find rust-shapeshift version in Cargo.lock".to_owned());
    }

    Ok(join_preserving_line_endings(content, &out))
}

fn replace_exact_version_line(
    content: &str,
    needle: &str,
    replacement: &str,
    file_label: &str,
) -> Result<String, String> {
    let Some((prefix, rest)) = content.split_once(needle) else {
        return Err(format!("Failed to find {needle} in {file_label}"));
    };

    Ok(format!("{prefix}{replacement}{rest}"))
}

fn update_skill_frontmatter(
    content: &str,
    old_ver: &str,
    new_ver: &str,
    file_label: &str,
) -> Result<String, String> {
    let needle = format!(r#"version: "{old_ver}""#);
    let replacement = format!(r#"version: "{new_ver}""#);
    let mut in_frontmatter = false;
    let mut replaced = false;
    let mut out = Vec::new();

    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if idx == 0 && trimmed == "---" {
            in_frontmatter = true;
            out.push(line.to_owned());
            continue;
        }
        if in_frontmatter && trimmed == "---" {
            in_frontmatter = false;
        }
        if in_frontmatter
            && !replaced
            && trimmed == needle
            && let Some((prefix, rest)) = line.split_once(&needle)
        {
            out.push(format!("{prefix}{replacement}{rest}"));
            replaced = true;
            continue;
        }
        out.push(line.to_owned());
    }

    if !replaced {
        return Err(format!(
            "Failed to find frontmatter {needle} in {file_label}"
        ));
    }

    Ok(join_preserving_line_endings(content, &out))
}

fn run(args: &[String]) -> Result<(), String> {
    let mut dry_run = false;
    let mut explicit_version: Option<&str> = None;

    for arg in args {
        if arg == "--dry-run" {
            dry_run = true;
        } else if arg == "--help" || arg == "-h" {
            println!("Usage: chore_release [--dry-run] [MAJOR.MINOR.PATCH[-suffix]]");
            return Ok(());
        } else if arg.starts_with('-') {
            return Err(format!("Unknown flag: {arg}"));
        } else if explicit_version.is_none() {
            explicit_version = Some(arg.as_str());
        } else {
            return Err(format!("Unexpected argument: {arg}"));
        }
    }

    let toml_path = Path::new("Cargo.toml");
    let lock_path = Path::new("Cargo.lock");
    let pkg_path = Path::new("package.json");
    let skill_path = Path::new("skills/rust-shapeshift/SKILL.md");
    let local_skill_path = Path::new(".agents/skills/rust-shapeshift/SKILL.md");

    let toml_raw = fs::read_to_string(toml_path)
        .map_err(|e| format!("Failed to read {}: {e}", toml_path.display()))?;
    let old_version = extract_cargo_toml_version(&toml_raw)?;
    let parsed_old = SemverParts::parse(&old_version)?;

    let new_version = match explicit_version {
        Some(v) => SemverParts::parse(v)?.format(),
        None => parsed_old.bump_patch().format(),
    };

    if new_version == old_version {
        return Err(format!("Version is already {new_version}"));
    }

    let lock_raw = fs::read_to_string(lock_path)
        .map_err(|e| format!("Failed to read {}: {e}", lock_path.display()))?;
    let pkg_raw = fs::read_to_string(pkg_path)
        .map_err(|e| format!("Failed to read {}: {e}", pkg_path.display()))?;
    let skill_raw = fs::read_to_string(skill_path)
        .map_err(|e| format!("Failed to read {}: {e}", skill_path.display()))?;

    let expected_toml_line = format!(r#"version = "{old_version}""#);
    let new_toml = replace_once_in_section(
        &toml_raw,
        "[package]",
        &expected_toml_line,
        &old_version,
        &new_version,
        "Cargo.toml",
    )?;
    let new_lock = update_cargo_lock(&lock_raw, &old_version, &new_version)?;
    let new_pkg = replace_exact_version_line(
        &pkg_raw,
        &format!(r#""version": "{old_version}""#),
        &format!(r#""version": "{new_version}""#),
        "package.json",
    )?;
    let new_skill = update_skill_frontmatter(
        &skill_raw,
        &old_version,
        &new_version,
        "skills/rust-shapeshift/SKILL.md",
    )?;

    let local_skill_update = if local_skill_path.exists() {
        let local_raw = fs::read_to_string(local_skill_path)
            .map_err(|e| format!("Failed to read {}: {e}", local_skill_path.display()))?;
        let updated = update_skill_frontmatter(
            &local_raw,
            &old_version,
            &new_version,
            ".agents/skills/rust-shapeshift/SKILL.md",
        )?;
        Some(updated)
    } else {
        None
    };

    let mut updated_files = vec![
        "Cargo.toml",
        "Cargo.lock",
        "package.json",
        "skills/rust-shapeshift/SKILL.md",
    ];
    if local_skill_update.is_some() {
        updated_files.push(".agents/skills/rust-shapeshift/SKILL.md");
    }

    if dry_run {
        println!("[dry-run] Would bump version: {old_version} => {new_version}");
        println!("[dry-run] Files: {}", updated_files.join(", "));
        return Ok(());
    }

    fs::write(toml_path, new_toml)
        .map_err(|e| format!("Failed to write {}: {e}", toml_path.display()))?;
    fs::write(lock_path, new_lock)
        .map_err(|e| format!("Failed to write {}: {e}", lock_path.display()))?;
    fs::write(pkg_path, new_pkg)
        .map_err(|e| format!("Failed to write {}: {e}", pkg_path.display()))?;
    fs::write(skill_path, new_skill)
        .map_err(|e| format!("Failed to write {}: {e}", skill_path.display()))?;
    if let Some(local_new) = local_skill_update {
        fs::write(local_skill_path, local_new)
            .map_err(|e| format!("Failed to write {}: {e}", local_skill_path.display()))?;
    }

    println!("Bumped version: {old_version} => {new_version}");
    println!("Updated: {}", updated_files.join(", "));
    println!("ci(release, cargo): bump manifest to {new_version}");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(err) = run(&args) {
        eprintln!("Error: {err}");
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bumps_patch_and_rolls_over_at_99() {
        assert_eq!(
            SemverParts::parse("1.0.17")
                .expect("valid")
                .bump_patch()
                .format(),
            "1.0.18"
        );
        assert_eq!(
            SemverParts::parse("1.0.99-alpha")
                .expect("valid")
                .bump_patch()
                .format(),
            "1.1.0-alpha"
        );
        assert_eq!(
            SemverParts::parse("1.99.99")
                .expect("valid")
                .bump_patch()
                .format(),
            "2.0.0"
        );
        assert!(SemverParts::parse("1.0").is_err());
    }

    #[test]
    fn updates_all_manifests_preserving_unrelated_versions_and_line_endings() {
        let toml = "[package]\nname = \"rust-shapeshift\"\nversion = \"1.0.17\"\n\n[dependencies]\nserde = \"1.0.17\"\n";
        let out_toml = replace_once_in_section(
            toml,
            "[package]",
            "version = \"1.0.17\"",
            "1.0.17",
            "1.0.18",
            "Cargo.toml",
        )
        .expect("toml updated");
        assert!(out_toml.contains("version = \"1.0.18\""));
        assert!(out_toml.contains("serde = \"1.0.17\""));

        let lock = "[[package]]\nname = \"libc\"\nversion = \"1.0.17\"\n\n[[package]]\nname = \"rust-shapeshift\"\nversion = \"1.0.17\"\n";
        let out_lock = update_cargo_lock(lock, "1.0.17", "1.0.18").expect("lock");
        assert!(out_lock.contains("name = \"libc\"\nversion = \"1.0.17\""));
        assert!(out_lock.contains("name = \"rust-shapeshift\"\nversion = \"1.0.18\""));

        let pkg = "{\r\n  \"name\": \"@sinkaroid/rust-shapeshift\",\r\n  \"version\": \"1.0.17\"\r\n}\r\n";
        let out_pkg = replace_exact_version_line(
            pkg,
            "\"version\": \"1.0.17\"",
            "\"version\": \"1.0.18\"",
            "package.json",
        )
        .expect("pkg");
        assert!(out_pkg.contains("\"version\": \"1.0.18\""));
        assert!(out_pkg.contains("\r\n"));

        let skill = "---\r\nname: rust-shapeshift\r\nversion: \"1.0.17\"\r\n---\r\nbody version: \"1.0.17\"\r\n";
        let out_skill =
            update_skill_frontmatter(skill, "1.0.17", "1.0.18", "skills/rust-shapeshift/SKILL.md")
                .expect("skill");
        assert!(out_skill.contains("---\r\nname: rust-shapeshift\r\nversion: \"1.0.18\""));
        assert!(out_skill.contains("body version: \"1.0.17\""));
    }
}
