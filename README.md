# Anime Wallpaper

轻量跨平台壁纸应用，计划采用 Tauri 2 + Rust，面向 Linux KDE／GNOME（Wayland、x86_64、Flatpak）与 Apple Silicon macOS 26+。

当前已完成 M0-04 最小 Tauri／Svelte 原型，并推进 M0-03 双路径连接：支持离线契约重放、yande.re API／网页匿名列表与受控预览、API 优先的有限回退。Linux KDE WebView 的三条链路已验证，Linux 原生 Release 可执行文件已生成；尚未完成 Flatpak、GNOME 或 Mac 包与实机验收。

## 开发资料

- [开发 Todo 与推进安排](TODO.md)
- [参考报告需求对照](REFERENCE_REQUIREMENTS.md)
- [源站接入与账号同步审视](SOURCE_ADAPTER_REVIEW.md)
- [开发环境与依赖基准](docs/DEVELOPMENT_BASELINE.md)
- [Git 上传与 CI 进度记录](docs/GIT_PROGRESS.md)
- [M0 原型验证记录](docs/validation/m0-prototype-2026-10-10.md)
- [API／网页双路径验证](docs/validation/dual-path-2026-10-10.md)
- [账号身份／个人评分模拟与写回测试方案](docs/validation/auth-simulation-2026-10-10.md)
- [虚拟网格原型验证](docs/validation/virtual-grid-2026-10-10.md)
- [显示设置持久化与密度／主题验证](docs/validation/display-settings-2026-10-11.md)
- [SQLite 存储与分级持久化验证](docs/validation/storage-2026-10-10.md)
- [结构化查询与能力校验](docs/validation/query-contract-2026-10-10.md)
- [基础标签搜索与双路径空结果验证](docs/validation/tag-search-2026-10-11.md)
- [有界预览内存缓存验证](docs/validation/preview-cache-2026-10-11.md)
- [逐预览取消与生命周期验证](docs/validation/preview-cancellation-2026-10-11.md)
- [可见预览优先调度验证](docs/validation/preview-priority-2026-10-11.md)
- [有界加载解码与分批显示验证](docs/validation/preview-decode-2026-10-11.md)
- [跨资源标识预览去重验证](docs/validation/preview-dedup-2026-10-11.md)
- [有界磁盘预览缓存与清理验证](docs/validation/preview-disk-2026-10-11.md)
- [GUI 参考](reference/UIrefer.jpg)
- [新增截图与分析](reference/README.md)
- [界面对齐与功能差距](docs/UI_ALIGNMENT.md)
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
npm run test:search
npm run test:preview
npm run test:performance
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run tauri -- dev
npm run tauri -- build --no-bundle -- --locked --offline
```

`setup-rust.sh` 下载并校验官方安装器，只安装到项目 `.tools`，不修改 shell 配置；已有本项目工具链时无需重复安装。干净环境先执行 `npm run rust -- fetch --locked --manifest-path src-tauri/Cargo.toml`，再运行上述离线测试。原生系统库要求见开发基准，不自动安装或升级宿主依赖。

`npm run dev` 仅启动前端开发服务器，浏览器不直接访问源站；完整链路请使用 `npm run tauri -- dev`。原型默认离线，新数据库分级 All，分级选择即时生效并由 Rust SQLite 保存、重启恢复；实时数据需在右上设置面板切换“数据”选项。“连接方式”可选择自动（API 优先）、API、网页读取，并显示实际路径。列表已使用虚拟网格，只挂载可见行与少量预留，支持滚动和缩放锚点。点击图片可查看低分辨率预览／元数据并在本页切换前后图，Esc 返回保留位置；还不是原图详情。设置支持图片信息开关、紧凑／标准／宽松网格和系统／浅色／深色主题，即时生效并由 SQLite 保存、重启恢复；调整密度保留首行图片锚点和行内比例。基础标签搜索已开放，标签补全、热门、账号、收藏、下载与壁纸尚未接入，相关入口禁用／标明待接入。完整存储接口、普通浏览流畅度与资源预算仍在 M1 验证；120 Hz不强求且不作为优先级或验收门槛。

自动模式仅在 API 受限／接口不可用／契约失效且网页能力已验证时尝试一次网页回退，不因空结果、断网、限流或身份错误切换。网页仅解析 DOM 和内嵌 JSON，不执行脚本；同一查询后续页固定读取路径，切换连接方式从第一页开始。当前验证 yande.re 列表及基础标签搜索网页；Konachan 正常网页契约仍未通过。

yande.re搜索框支持最多两项包含／排除标签，以空格分隔，例如`landscape -genshin_impact`；Enter提交，清空提交返回最新列表。查看页标签可点击检索，分级始终沿用独立选择，输入不接受`rating:`等元标签／通配符。离线只精确匹配三条夹具，不模拟源站别名或全站查询。标签补全、更多组合、尺寸／比例／总分、排序、保存搜索和Konachan搜索仍待接入；空结果网页已与公共登录弹窗／真正登录页区分。

预览正文使用进程内 LRU，暂定上限 16 MiB／128 条；磁盘正文暂定 128 MiB／1024 条，可跨重启复用。同一已验证预览 URL 可跨查询复用，旧查询资源标识仍会失效。这些上限只覆盖压缩正文，不能作为 WebView 解码内存、缓存索引或整个进程树预算；实际性能预算仍待 M1 验证。

磁盘缓存由 Rust 专用线程管理，位于 Tauri 应用缓存目录的 `previews-v1`，与业务数据库目录分离。临时文件写完后重命名，读取检查长度／JPEG 前缀／SHA-256；损坏或缺失按缓存未命中处理。缓存不可用时继续使用内存／网络。设置面板“清除预览缓存”撤销旧租约并重新读取第一页，只清理预览缓存，保留设置与业务文件；失败会显示提示。目录、恢复及验证边界见磁盘缓存记录。

预览卡片挂载时申请独立资源租约，离屏卸载时释放，Rust 会取消该租约的等待或传输并回收额度；重新进入网格时可申请新租约、复用缓存。快速往返滚动或 IPC 迟到时，旧卡片清理只释放自己的租约。WebView 已解码图片的内存释放仍需性能实测。

预览网络调度优先放行排队中的可见项，最多 4 个并发；新预取只在活动预取少于 1 个时进入，滚动后动态更新优先级。已经开始的传输保留，离屏卸载仍会取消。

不同资源标识引用同一已验证预览 URL 时，共用串行读取与正文缓存，避免同时重复下载；共享请求按仍有效的可见需求调整优先级。取消等待者不影响其他挂载；当前传输发起者取消时停止传输，其余等待者可重新读取，不产生脱离租约的后台任务。

前端共享队列同时控制最多 4 个加载／解码任务，等待期间不申请资源租约。图片解码完成后每帧最多显示 2 张，始终使用同一个图片元素。离屏取消立即释放租约，尚未返回的原生解码仍计入活动额度；尺寸匹配预览、慢网／下载竞争与性能预算仍待验证。

本机 NVIDIA／Wayland 默认运行曾报 GBM 缓冲创建失败，已验证的临时启动方式为：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 npm run tauri -- dev
# 或运行本机原生 Release 产物
WEBKIT_DISABLE_DMABUF_RENDERER=1 .tools/target/release/anime-wallpaper
```

此变量仅作用于启动进程，未改变系统驱动或全局配置；不能据此宣称 GPU 加速或性能验收通过。受控预览仅允许已验证的 yande.re JPEG 预览路径，禁止重定向、任意 URL 和本地文件路径。Konachan 本次 Rust API／网页请求均为 403，并显示访问受限错误。

Linux 离线性能场景使用专门的 Release 测试构建（生产构建不包含测量 IPC／脚本）：

```bash
npm run build
npm run rust -- build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
kscreen-doctor -o
# 用当前实际刷新率替换 160；output 必须是全新专属目录。
python3 scripts/measure_performance.py --output .tools/runtime/performance-run --refresh-hz 160
```

运行约 20 秒，自动完成千条离线 SVG 网格的静止、下滚、上滚、稳定阶段；`report.json` 保存 rAF 原始时间戳、p95／p99、按显示模式估算的缺失回调和每 200ms 的进程树 CPU／RSS／PSS，`runtime/` 保存隔离的应用数据，`webview.log` 保存本地测试日志。rAF 不等于实际呈现帧，RSS 求和含共享页，短命进程／瞬时峰值可能漏采。场景不覆盖 JPEG、源站网络、预览磁盘冷热缓存或下载竞争，不能据此冻结完整性能预算；完整边界见 [性能基线记录](docs/validation/performance-2026-10-11.md)。测量期间保持窗口可见；隐藏时报告失败，不改变桌面刷新率。

GitHub Actions 配置了 Linux／macOS 的类型检查、离线测试和原生 Release 构建；已由首次进度上传触发，结果见 [Git 进度记录](docs/GIT_PROGRESS.md)。当前缺 Flatpak SDK／builder，GNOME 和 Mac 基准待实机补齐，详见验证记录。
