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
if [[ ${1:-} == --verified-baseline ]]; then
  # 与 CLI 正式构建相同的普通 custom-protocol 特性；不启动配置文件监视器。
  cargo build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol > .tools/release-evidence/appimage-build.log 2>&1
  appdir=.tools/release-evidence/AppDir
  python3 scripts/appimage/rebuild_verified_appdir.py \
    --baseline "${ANIMEWALLPAPER_BASELINE_APPDIR:?verified baseline required}" \
    --audit "${ANIMEWALLPAPER_BASELINE_AUDIT:?baseline audit required}" \
    --binary .tools/target/release/anime-wallpaper --project /workspace --output "$appdir"
else
  npm run tauri -- build --config '{"build":{"beforeBuildCommand":""}}' --bundles appimage -- --locked --offline > .tools/release-evidence/appimage-build.log 2>&1
  appdir=.tools/target/release/bundle/appimage/animewallpapers.AppDir
fi
python3 scripts/appimage/prepare_appdir.py "$appdir"
python3 scripts/appimage/electron_runtime.py \
  --archive "${ANIMEWALLPAPER_ELECTRON_ARCHIVE:?locked Electron archive required}" --appdir "$appdir"
install -m 755 /usr/bin/secret-tool "$appdir/usr/bin/secret-tool"
python3 scripts/appimage/audit_bundle.py \
  --appdir "$appdir" \
  --native .tools/target/release/anime-wallpaper \
  --apprun .tools/bundle-cache/tauri/AppRun-x86_64 \
  --electron-archive "$ANIMEWALLPAPER_ELECTRON_ARCHIVE" \
  --output .tools/release-evidence/bundle-audit.json
