#!/usr/bin/env bash
set -euo pipefail
project_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
trial_root="$project_root/.tools/ordinary/konachan-features-2026-11-02"
trial_data="$project_root/.tools/ordinary/konachan-features-2026-11-02/runtime"
electron_binary="/usr/lib/electron43/electron"
if [[ ! -x "$electron_binary" ]]; then
  echo '缺少已验证的本机 Electron 43 原生宿主；未启动，不回退到失败路线。' >&2
  exit 1
fi
if ! (cd -- "$trial_root" && sha256sum --check --status binary.sha256); then
  echo '候选程序不存在或摘要不符，请保留目录并核对交付。' >&2
  exit 1
fi
if LC_ALL=C grep -a -qE 'M0_SMOKE_START|ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1' "$trial_root/anime-wallpaper"; then
  echo '候选是诊断构建，不能作为普通试用程序启动。' >&2
  exit 1
elif [[ $? -ne 1 ]]; then
  echo '无法检查候选程序，未启动。' >&2
  exit 1
fi
# 功能候选使用独立数据，迁移021不触及旧候选或正式包的数据。
umask 077
mkdir -p -- "$trial_data/data" "$trial_data/config" "$trial_data/cache"
exec 9>"$trial_data/run.lock"
if ! flock -n 9; then
  echo '旧Konachan候选仍在运行，请正常退出旧窗口后启动本轮候选。' >&2
  exit 1
fi
for desktop_key in XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME GDK_BACKEND WEBKIT_DISABLE_DMABUF_RENDERER; do
  desktop_backup="ANIMEWALLPAPER_DESKTOP_$desktop_key"
  if [[ -v $desktop_key ]]; then
    export "$desktop_backup=${!desktop_key}"
  else
    unset "$desktop_backup"
  fi
done
export ANIMEWALLPAPER_DESKTOP_ENV_V1=1
export XDG_DATA_HOME="$trial_data/data"
export XDG_CONFIG_HOME="$trial_data/config"
export XDG_CACHE_HOME="$trial_data/cache"
# 主界面继续使用原有呈现基线；Rust为Electron子角色清除这两个WebKit变量。
export GDK_BACKEND=x11
export WEBKIT_DISABLE_DMABUF_RENDERER=1
export ANIMEWALLPAPER_KONACHAN_ELECTRON="$electron_binary"
exec "$trial_root/anime-wallpaper"
