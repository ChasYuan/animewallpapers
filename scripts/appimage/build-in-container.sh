#!/usr/bin/env bash
set -euo pipefail
cd /workspace
export PATH="/workspace/.tools/pinned-node-bin:/workspace/.tools/cargo/bin:$PATH"
export CARGO_HOME=/workspace/.tools/cargo RUSTUP_HOME=/workspace/.tools/rustup
export CARGO_TARGET_DIR=/workspace/.tools/target CARGO_BUILD_JOBS=4
export XDG_CACHE_HOME=/workspace/.tools/bundle-cache
export RUSTFLAGS='-C target-cpu=x86-64'
export APPIMAGE_EXTRACT_AND_RUN=1
export LDAI_RUNTIME_FILE=/workspace/.tools/release-evidence/runtime/runtime-x86_64
mkdir -p .tools/release-evidence
dpkg-query -W -f='${binary:Package}\t${Version}\t${source:Package}\t${source:Version}\n' > .tools/release-evidence/build-packages.tsv
cp /gtk-build/meson-logs/meson-log.txt .tools/release-evidence/gtk-configure.log
cp /gtk-build/meson-info/intro-buildoptions.json .tools/release-evidence/gtk-options.json
if ldd /usr/lib/x86_64-linux-gnu/libgtk-3.so.0 | grep -Ei 'tinysparql|tracker-sparql'; then
  echo 'GTK still links Tracker/TinySPARQL' >&2
  exit 1
fi
cargo fmt --check --manifest-path src-tauri/Cargo.toml
npm run build > .tools/release-evidence/frontend-build.log 2>&1
if [[ ${1:-} != --resume-after-default ]]; then
  cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml > .tools/release-evidence/rust-default.log 2>&1
fi
cargo test --release --locked --offline --manifest-path src-tauri/Cargo.toml --all-features > .tools/release-evidence/rust-all-features.log 2>&1
cargo clippy --release --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings > .tools/release-evidence/clippy.log 2>&1
npm run tauri -- build --config '{"build":{"beforeBuildCommand":""}}' --bundles appimage -- --locked --offline > .tools/release-evidence/appimage-build.log 2>&1
appdir=.tools/target/release/bundle/appimage/animewallpapers.AppDir
python3 scripts/appimage/prepare_appdir.py "$appdir"
python3 scripts/appimage/audit_bundle.py \
  --appdir .tools/target/release/bundle/appimage/animewallpapers.AppDir \
  --native .tools/target/release/anime-wallpaper \
  --apprun .tools/bundle-cache/tauri/AppRun-x86_64 \
  --output .tools/release-evidence/bundle-audit.json
