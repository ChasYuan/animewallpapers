#!/usr/bin/env bash
set -euo pipefail
project_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
electron_binary="/usr/lib/electron43/electron"
desktop_profile=release
# K普通写回已有旧候选GUI反馈，源码默认开放；1.0.5直接星级交互仍待实机试用。
# 旧受控开关不继承，诊断构建仍不能由普通开关解除单图范围。
unset ANIMEWALLPAPER_K_API_WRITE_TRIAL
export ANIMEWALLPAPER_K_API_WRITE=1
for option in "$@"; do
case "$option" in
--debug) desktop_profile=debug ;;
--konachan-api-write) export ANIMEWALLPAPER_K_API_WRITE=1 ;;
--konachan-read-only) export ANIMEWALLPAPER_K_API_WRITE=0 ;;
--encrypted-runtime)
  python3 "$project_root/scripts/appimage/electron_runtime.py" \
    --archive "$project_root/.tools/runtime/electron-v43.8.6-linux-x64.zip" \
    --appdir "$project_root/.tools/runtime/desktop-encrypted-43.8.6" --encrypt-cookies --check
  electron_binary="$project_root/.tools/runtime/desktop-encrypted-43.8.6/usr/lib/animewallpapers/konachan-electron/electron"
  ;;
*)
  echo '用法：run-electron-trial.sh [--debug] [--encrypted-runtime] [--konachan-read-only|--konachan-api-write]' >&2
  exit 1
  ;;
esac
done
if [[ ! -x "$electron_binary" || ! -f "$project_root/.tools/desktop-build-$desktop_profile.json" ]]; then
  echo '缺少 Electron43 或 Electron试用构建；先按开发指南执行 npm run build:desktop。' >&2
  exit 1
fi
# 固定独立试用数据，启动器不覆盖旧程序或正式数据，不关闭沙箱。
unset ELECTRON_RUN_AS_NODE
export ANIMEWALLPAPER_DESKTOP_PROFILE="$desktop_profile"
exec "$electron_binary" "$project_root/desktop/main.cjs"
