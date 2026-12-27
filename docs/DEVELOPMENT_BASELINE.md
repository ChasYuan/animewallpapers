# 开发环境、工具链与数据目录

<a id="gtk隔离构建原型2026-10-28"></a>
更新：2026-12-27。本文件记录当前项目的锁定工具链、专用目录归属、隔离边界与清理恢复方法；日常运行与检查命令见[开发指南](DEVELOPMENT.md)，当前程序身份见[STATUS](../STATUS.md)。旧 Tauri／WebKitGTK 测量脚本、容器构建与历史采集原文保留于 Git 历史（提交 `2e77f0f` 及以前）与[验证索引](validation/README.md)，不再作为现行手册。

## 当前项目锁定版本

精确传递依赖版本以 `package-lock.json` 与 `backend/Cargo.lock` 为准，许可声明见[依赖清单](DEPENDENCY_LICENSES.md)与[第三方声明](THIRD_PARTY_NOTICES.md)。

| 工具／核心依赖 | 当前版本与来源 |
| --- | --- |
| Node／npm | `26.11.1`／`12.2.0`（`.node-version`、`package.json`；项目专用 `.tools/pinned-node-bin`） |
| Rust 工具链 | `1.99.0`（`minimal`＋`rustfmt`＋`clippy`，`rust-toolchain.toml`、`scripts/setup-rust.sh`；Windows CI 使用 `x86_64-pc-windows-msvc`） |
| Electron 运行时 | 随包锁定 `43.8.6`（`scripts/appimage/electron-runtime.json`，覆盖 `linux_x64` 与 `win32_x64`）；Linux 源码启动器复用本机 `/usr/lib/electron43/electron` |
| 前端框架 | `svelte 5.57.2`、`typescript 6.0.3`、`vite 8.3.4`、`svelte-check 4.7.6`、`@sveltejs/vite-plugin-svelte 7.3.1` |
| Rust 核心依赖 | `rusqlite 0.40.2 (bundled)`、`reqwest 0.12 (rustls-tls)`、`tokio 1`、`image 0.25.10 (jpeg/png)`、`sha2 0.10.9`、`md-5 0.10.6`、`zeroize 1.9.1`、`flate2 1.1.10 (zlib-rs)`、`libc 0.2.190`；Windows 目标新增 `windows-sys 0.61.2` |
| 打包与验证脚本 | 系统 Python 3 标准库；Linux AppImage 工具锁定于 `scripts/appimage/toolchain-1.0.7.json`（appimagetool 1.9.1、type2-runtime）；Windows 单文件便携 EXE 由 `scripts/package_windows.py` 封装原生 `portable-launcher`（CI `windows-2022` 构建与自解压校验） |

## 安装与日常运行

项目复用专用 Node／npm、Rust 工具链与缓存，不修改宿主包、默认工具链或 shell 配置。本机开发时在当前 shell 激活锁定 Node／npm：

```bash
export PATH="$PWD/.tools/pinned-node-bin:$PATH"
export npm_config_cache="$PWD/.tools/npm-cache"
node --version && npm --version
```

新环境离线／隔离准备（已就绪环境无需重复执行）：

```bash
npm_config_cache="$PWD/.tools/npm-cache" npm ci --ignore-scripts --no-audit --no-fund
bash scripts/setup-rust.sh
npm run rust -- fetch --locked --manifest-path backend/Cargo.toml
```

- `scripts/project-env.sh` 仅在当前命令内设置项目专用 `CARGO_HOME`、`.tools/rustup` 与 `CARGO_TARGET_DIR=.tools/target`。
- 离线验签 npm provenance 使用 `node scripts/verify_npm_provenance.mjs` 与 `.tools/runtime/sigstore-tuf-1.0.12-2026-11-18/`；宿主仅只读复用 `/usr/lib/node_modules/npm`。
- 公开依赖公告离线／联网查询仍由 `scripts/query_dependency_advisories.py` 提供。

## 目录归属与清理边界

| 目录／文件 | 用途与保护级别 |
| --- | --- |
| `node_modules/`、`dist/` | 前端依赖与独立 Vite 输出（Git 忽略）；可随时重建 |
| `.tools/cargo`、`.tools/rustup`、`.tools/node-v26.11.1-linux-x64`、`.tools/npm-12.2.0`、`.tools/pinned-node-bin`、`.tools/npm-cache`、`.tools/downloads` | 项目专用工具链与离线源缓存；继续开发保留 |
| `.tools/appimage-1.0.7-tools` | `scripts/prepare_appimage_tools.py` 默认锁定的 AppImage 工具与源码缓存；继续打包保留 |
| `.tools/runtime/desktop-encrypted-43.8.6`、`electron-v43.8.6-*`、`sigstore-tuf-1.0.12-2026-11-18`、`pinned-node-2026-10-28` | `--encrypted-runtime` 加密运行时、锁定 Electron 压缩包、最新离线 TUF 缓存与固定 Node 回执；保留 |
| `.tools/target/{release,debug}/desktop-worker`、`.tools/electron-ui`、`.tools/electron-debug-ui`、`.tools/desktop-build-*.json` | 现行桌面构建产物与启动清单；仅在重建后更新 |
| `.tools/electron-d1/{data,profile}` | 本机源码试用数据库与 Electron 配置；**用户数据，禁止按缓存清理** |
| `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/` | Linux 正式 AppImage 日常数据目录；**用户数据，不随工具清理** |
| `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\` | Windows 单文件便携版日常数据目录；**用户数据，升级保留、不随运行时缓存清理** |
| `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.portable-runtime\` | Windows 单文件便携版自解压运行时缓存；仅含版本校验运行时，升级新版自动回收旧版 |
| `releases/<版本>/` | 冻结的正式 AppImage 交付目录（Git 忽略）；至少保留当前版与回退版 |
| `.tools/snapshots/`、`.tools/trial-data/`、`.tools/trials/`、`.tools/manual/`、`.tools/account-write/`、`.tools/ordinary/`、`.tools/cleanup/` | 历史源码快照、早期试用／受控测试数据与清理审计记录；按需经明确授权后再清理 |

常规安全清理 Rust 中间缓存可使用 `npm run rust -- clean --manifest-path backend/Cargo.toml`（会移除已构建 worker，试用前需重新 `npm run build:desktop`），不会触及工具链缓存或用户数据。

## 清理记录

- **2026-11-27 临时产物与旧包清理**：第一阶段移除 `.tools/target/debug/{incremental,examples}`、`.tools/target/debug/deps` 下 115 份旧哈希可执行文件（保留 `.rlib`/`.rmeta` 与顶层 `desktop-worker`）、40 个一次性解包／旧候选目录、262 个根目录旧日志／临时归档、`.tools/runtime/` 下 2870 项历史测量批次以及 `__pycache__` 与过时 `dist/`（逻辑 79.54 GiB，实释 29.34 GiB）；第二阶段经用户确认进一步清理 `releases/1.0.4`–`1.0.11/`、`.tools/{snapshots,ordinary,trial-data,trials}/` 与 `docs/design/1.0.11/images/`（逻辑 2.20 GiB，实释 1.96 GiB）。清理后 `.tools/` 约 8.5 GiB、`releases/` 仅保留 1.0.12 与 1.0.13（259 MiB）；`.tools/electron-d1/`、加密运行时与核心工具链完好无损。
- **更早清理**：2026-11-05 退役旧 Tauri／WebKit 工具链与脚本（[记录](validation/retired-tools-cleanup-2026-11-05.json)）；2026-11-04 与 2026-10-28 构建及旧测试产物清理明细保留于 `.tools/cleanup/`。

## 本机参考硬件基线（2026-10-10 采集）

用于复验对照的原始本机硬件信息（非每次重采；复验须记录当次实际值，原始记录见[KDE JSON](validation/linux-kde-2026-10-10.json)）：CachyOS rolling（x86_64）、8-Core x86_64 CPU（8C/16T、32 GiB）、Desktop GPU、KDE Plasma／KWin Wayland＋Xwayland、3840×2160 @ 160 Hz（1.5 缩放）、Secret Service + `/usr/bin/secret-tool`。
