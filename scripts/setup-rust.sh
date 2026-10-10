#!/usr/bin/env bash
set -euo pipefail
project_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$project_root"
export CARGO_HOME="$project_root/.tools/cargo"
export RUSTUP_HOME="$project_root/.tools/rustup"
case "$(uname -s)/$(uname -m)" in
  Linux/x86_64) target=x86_64-unknown-linux-gnu ;;
  Darwin/arm64) target=aarch64-apple-darwin ;;
  *) echo '仅支持 Linux x86_64 与 Apple Silicon Mac' >&2; exit 1 ;;
esac
mkdir -p .tools/downloads
installer_url="https://static.rust-lang.org/rustup/archive/1.29.1/$target/rustup-init"
curl --fail --location --max-time 120 "$installer_url" -o .tools/downloads/rustup-init
curl --fail --location --max-time 30 "$installer_url.sha256" -o .tools/downloads/rustup-init.sha256
python3 - <<'PY'
import hashlib, pathlib
p = pathlib.Path('.tools/downloads/rustup-init')
if hashlib.sha256(p.read_bytes()).hexdigest() != p.with_suffix('.sha256').read_text().split()[0]:
    raise SystemExit('Rust 安装器校验失败，停止安装')
p.chmod(0o755)
PY
# 仅设置项目专用 rustup 默认版本，不写 shell 配置或共享 rustup 目录。
.tools/downloads/rustup-init -y --no-modify-path --profile minimal --default-toolchain 1.99.0 --component rustfmt,clippy
