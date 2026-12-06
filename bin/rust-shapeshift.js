#!/usr/bin/env node
const { spawnSync } = require("child_process");
const fs = require("fs");
const path = require("path");

function getBinaryPath() {
  const isWin = process.platform === "win32";
  const binName = isWin ? "rust-shapeshift.exe" : "rust-shapeshift";

  const localTarget = path.join(__dirname, "..", "target", "release", binName);
  if (fs.existsSync(localTarget)) return localTarget;

  const rootBin = path.join(__dirname, binName);
  if (fs.existsSync(rootBin)) return rootBin;

  const pkg = `@sinkaroid/rust-shapeshift-${process.platform}-${process.arch}`;
  try {
    const directBin = path.join(path.dirname(require.resolve(`${pkg}/package.json`)), "bin", binName);
    if (fs.existsSync(directBin)) {
      if (!isWin) try { fs.chmodSync(directBin, 0o755); } catch {}
      return directBin;
    }
  } catch {}

  console.error(`rust-shapeshift binary not found for ${process.platform}-${process.arch}. Build via 'cargo build --release'`);
  process.exit(1);
}

process.exit(spawnSync(getBinaryPath(), process.argv.slice(2), { stdio: "inherit" }).status ?? 0);
