#!/usr/bin/env bash
set -euo pipefail
project_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
trial_binary="$project_root/.tools/target/release/anime-wallpaper"
if [[ ! -x "$trial_binary" ]]; then
  echo '尚无本机 Release，请先执行 npm run tauri -- build --no-bundle -- --locked --offline' >&2
  exit 1
fi
if LC_ALL=C grep -a -qF 'M0_SMOKE_START' "$trial_binary"; then
  echo '当前产物是诊断构建。请先执行 npm run tauri -- build --no-bundle -- --locked --offline 恢复普通 Release。' >&2
  exit 1
elif [[ $? -ne 1 ]]; then
  echo '无法检查试用产物，请确认文件可读并重新构建普通 Release。' >&2
  exit 1
fi
trial_data="$project_root/.tools/trial-data"
umask 077
mkdir -p -- "$trial_data/data" "$trial_data/config" "$trial_data/cache"
exec 9>"$trial_data/run.lock"
if ! flock -n 9; then
  echo '搜索浏览试用已在运行，请返回已有窗口。' >&2
  exit 1
fi
export XDG_DATA_HOME="$trial_data/data"
export XDG_CONFIG_HOME="$trial_data/config"
export XDG_CACHE_HOME="$trial_data/cache"
export GDK_BACKEND=x11
export WEBKIT_DISABLE_DMABUF_RENDERER=1
exec "$trial_binary"
