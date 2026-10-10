# Anime Wallpaper

轻量跨平台壁纸应用，计划采用 Tauri 2 + Rust，面向 Linux KDE／GNOME（Wayland、x86_64、Flatpak）与 Apple Silicon macOS 26+。

当前已完成 M0-04 最小 Tauri／Svelte 原型，并推进 M0-03 双路径连接：支持离线契约重放、yande.re API／网页匿名列表与受控预览、API 优先的有限回退。Linux KDE WebView 的三条链路已验证，Linux 原生 Release 可执行文件已生成；尚未完成 Flatpak、GNOME 或 Mac 包与实机验收。

## 开发资料

- [开发 Todo 与推进安排](TODO.md)
- [参考报告需求对照](REFERENCE_REQUIREMENTS.md)
- [源站接入与账号同步审视](SOURCE_ADAPTER_REVIEW.md)
- [开发环境与依赖基准](docs/DEVELOPMENT_BASELINE.md)
- [M0 原型验证记录](docs/validation/m0-prototype-2026-10-10.md)
- [API／网页双路径验证](docs/validation/dual-path-2026-10-10.md)
- [账号身份／个人评分模拟与写回测试方案](docs/validation/auth-simulation-2026-10-10.md)
- [虚拟网格原型验证](docs/validation/virtual-grid-2026-10-10.md)
- [SQLite 存储与分级持久化验证](docs/validation/storage-2026-10-10.md)
- [结构化查询与能力校验](docs/validation/query-contract-2026-10-10.md)
- [GUI 参考](reference/UIrefer.jpg)
- [旧应用复核报告](reference/Yande_LCH_APPX_复核报告.txt)

首版目标为双站浏览／搜索、下载、本地收藏、手动桌面壁纸，以及可选的 Konachan／yande.re 账号收藏与评分读写。应用配置与历史保存在本地，优先验证图片浏览性能。

按 Todo 的 M0 至 M5 分阶段开展工作。Konachan 接入、源站账号契约和两端性能仍需实际验证；仓库初始化不代表已完成应用开发。

## 当前可执行命令

使用 Node 26.11.1、npm 12.2.0、Python 3、项目 Rust 1.99.0。依赖由 npm／Cargo 锁文件固定：

```bash
npm_config_cache="$PWD/.tools/npm-cache" npm ci --ignore-scripts --no-audit --no-fund
bash scripts/setup-rust.sh
npm run env:baseline
python3 scripts/collect_environment.py --display
npm run check
npm run test:grid
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run tauri -- dev
npm run tauri -- build --no-bundle -- --locked --offline
```

`setup-rust.sh` 下载并校验官方安装器，只安装到项目 `.tools`，不修改 shell 配置；已有本项目工具链时无需重复安装。干净环境先执行 `npm run rust -- fetch --locked --manifest-path src-tauri/Cargo.toml`，再运行上述离线测试。原生系统库要求见开发基准，不自动安装或升级宿主依赖。

`npm run dev` 仅启动前端开发服务器，浏览器不直接访问源站；完整链路请使用 `npm run tauri -- dev`。原型默认离线，新数据库分级 All，分级选择即时生效并由 Rust SQLite 保存、重启恢复；实时数据需切换“数据”选项。“连接方式”可选择自动（API 优先）、API、网页读取，并显示实际路径。列表已使用虚拟网格，只挂载可见行与少量预留，支持滚动和缩放锚点。暂无搜索、详情、收藏、下载或壁纸操作。完整存储接口、预览调度与高刷性能仍在 M1 验证。

自动模式仅在 API 受限／接口不可用／契约失效且网页能力已验证时尝试一次网页回退，不因空结果、断网、限流或身份错误切换。网页仅解析 DOM 和内嵌 JSON，不执行脚本；同一查询后续页固定读取路径，切换连接方式从第一页开始。当前只验证 yande.re 列表网页；Konachan 正常网页契约仍未通过。

本机 NVIDIA／Wayland 默认运行曾报 GBM 缓冲创建失败，已验证的临时启动方式为：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 npm run tauri -- dev
# 或运行本机原生 Release 产物
WEBKIT_DISABLE_DMABUF_RENDERER=1 .tools/target/release/anime-wallpaper
```

此变量仅作用于启动进程，未改变系统驱动或全局配置；不能据此宣称 GPU 加速或 120 Hz 达标。受控预览仅允许已验证的 yande.re JPEG 预览路径，禁止重定向、任意 URL 和本地文件路径。Konachan 本次 Rust API／网页请求均为 403，并显示访问受限错误。

GitHub Actions 配置了 Linux／macOS 的类型检查、离线测试和原生 Release 构建；工作流尚未在远端运行。当前缺 Flatpak SDK／builder，GNOME 和 Mac 基准待实机补齐，详见验证记录。
