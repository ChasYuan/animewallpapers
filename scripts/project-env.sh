#!/usr/bin/env bash
set -euo pipefail
project_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# 工具、缓存和构建产物只写入当前项目，不改变调用者环境。
export CARGO_HOME="$project_root/.tools/cargo"
export RUSTUP_HOME="$project_root/.tools/rustup"
export CARGO_TARGET_DIR="$project_root/.tools/target"
export PATH="$CARGO_HOME/bin:$PATH"
export MACOSX_DEPLOYMENT_TARGET=26.0
cd "$project_root"
case "${1:-}" in
  cargo) shift; exec cargo "$@" ;;
  tauri) shift; exec "$project_root/node_modules/.bin/tauri" "$@" ;;
  *) echo '用法：bash scripts/project-env.sh cargo|tauri [参数]' >&2; exit 2 ;;
esac
