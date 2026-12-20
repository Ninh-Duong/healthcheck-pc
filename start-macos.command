#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

echo "=============================================================================="
echo "  PC HEALTH CHECK — macOS LAUNCHER & ENVIRONMENT SETUP"
echo "=============================================================================="

echo "[1/3] Checking Rust toolchain (cargo)..."
if ! command -v cargo >/dev/null 2>&1; then
  echo "      Installing Rust via rustup..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

echo "[2/3] Checking optional deep NVMe SMART package (smartmontools)..."
if ! command -v smartctl >/dev/null 2>&1 && command -v brew >/dev/null 2>&1; then
  echo "      Installing smartmontools via Homebrew (best-effort)..."
  brew install smartmontools || true
fi

BIN="./target/release/healthcheck-pc"
if [ ! -x "$BIN" ] || [ -n "$(find src Cargo.toml -newer "$BIN" 2>/dev/null)" ]; then
  echo "[3/3] Building release binary..."
  cargo build --release
else
  echo "[3/3] Release binary is up to date."
fi

exec "$BIN" "$@"
