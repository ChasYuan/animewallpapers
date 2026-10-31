#!/usr/bin/env bash
set -euo pipefail
project_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
build_root="$project_root/.tools/appimage-build"
mkdir -p "$build_root"/{runtime,storage,run,tmp}
chmod 700 "$build_root/runtime"
export XDG_RUNTIME_DIR="$build_root/runtime"
exec podman --root "$build_root/storage" --runroot "$build_root/run" \
  --tmpdir "$build_root/tmp" --storage-driver vfs --cgroup-manager cgroupfs "$@"
