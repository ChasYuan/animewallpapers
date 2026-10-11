# M0-02 开发基准与原型依赖

2026-10-11 基础标签搜索无新增依赖或宿主变更。Rust只读元数据及KDE Release离线／API／网页搜索验证通过；保留`.tools/runtime/search-2026-10-11/{cache,data,config}`供复核，原始临时官方文档／空搜索HTML已清理。记录与边界见[搜索验证](validation/tag-search-2026-10-11.md)，清理只处理确认归属的本项目测试目录。

2026-10-11 显示设置继续复用现有工具链／依赖，新增业务库003迁移，无安装或宿主变更。保留`.tools/runtime/display-2026-10-11/`与`display-regression-2026-10-11/`的隔离XDG测试数据供复核；保存／重启恢复与千条网格Release回归通过，见[显示设置验证](validation/display-settings-2026-10-11.md)。清理仅处理确认归属的本次测试目录。

2026-10-11 M1-05 新增标准库 Python 测量脚本与测试构建专用 WebView 场景，无新增依赖／宿主变更。保留 `.tools/runtime/performance-2026-10-11-run1/` 的隔离运行数据、日志、报告与测量二进制副本；普通 Release 产物随后重新构建。当前160 Hz模式未改变，完整资源预算未冻结；用户随后确认高刷非优先、非强制，实际数据与清理边界见[性能基线](validation/performance-2026-10-11.md)。

2026-10-11 界面对齐继续复用现有环境与锁文件，无新增依赖或宿主变更。保留专用 `.tools/runtime/reference-ui-2026-10-11/{cache,data,config}` 用于 KDE WebView 回归；仅进程级 XDG 与 NVIDIA 兼容变量。清理时先确认目录归属，仅处理该项目测试目录，不删除常规用户数据或共享缓存。实施与验证见 [界面对齐记录](UI_ALIGNMENT.md)。

采集／核验日期：2026-10-10（Asia/Shanghai）。前半部分保留建工程前基准；后续工程、工具链与实际构建结果见末尾“M0-04 推进”。性能与跨平台验收仍未通过。

## 开发标识与工具选择

- 开发应用 ID：`io.github.ChasYuan.animewallpaper`，根据仓库 owner／名称确定；后续 Tauri identifier 与 Flatpak app-id 统一使用。遵循 [Tauri identifier 约束](https://v2.tauri.app/reference/config/#identifier)。这是本地开发决定，未注册分发渠道。
- 前端采用 Svelte 5 + TypeScript + Vite，使用 npm 管理依赖，不引入 SvelteKit／Web 服务。
- Node `26.11.1`、npm `12.2.0` 与当前实测环境一致，分别记录在 `.node-version` 与 `package.json`。这是原型基准，不表示已决定发行 CI 的长期支持版本。
- HTTP／SQLite 仍由 Rust 管理；本项不提前选定数据库、安全存储或壁纸插件，按 M0 原型结果确定。

## 平台基准

| 项目 | Linux KDE 实测 | Linux GNOME | Mac |
| --- | --- | --- | --- |
| 系统／架构 | CachyOS rolling、Linux `7.2.9-1-cachyos`、x86_64 | 无 GNOME 运行会话 | 无 macOS 设备／工具链 |
| 桌面／协议 | Plasma／KWin `6.7.5`、Wayland | 待采集 | 目标 macOS 26+／Apple Silicon，待采集 |
| GPU／驱动 | Desktop GPU、NVIDIA open kernel module `nvidia-driver` | 待采集 | 待采集 |
| 实际显示模式 | DP-1、3840×2160 @160 Hz、缩放 1.5、VRR Never、HDR 关闭 | 待采集 | 待采集 |
| 可选显示模式 | 3840×2160 @120／60 Hz；未切换模式 | 待采集 | 待采集 |
| C 工具 | GCC `16.2.1`、Clang `23.1.1`、make／pkg-config 可用 | 待采集 | Xcode／SDK 待采集 |
| Rust／Cargo | 命令和常见用户工具链目录均不存在 | 待采集 | 待采集 |
| GTK／WebKitGTK／JSC | `3.24.52`／`2.54.1`／`2.54.1` | 待采集 | WKWebView 待运行验证 |
| libsoup／OpenSSL／librsvg | `3.8.0`／`3.6.5`／`2.63.2` | 待采集 | 待采集 |
| Flatpak | `1.18.4`；有 Platform 25.08／26.08 和匹配 NVIDIA GL 扩展；缺 SDK 与 flatpak-builder | 安装 GNOME Platform 不等于 GNOME 会话验收 | 不适用 |
| Portal 包 | xdg-desktop-portal `1.22.1`、KDE backend `6.7.5`、GTK backend `1.15.3` | 待运行验证 | 不适用 |

原始采集结果：[KDE 基准 JSON](validation/linux-kde-2026-10-10.json)。额外版本来自 `pacman -Q plasma-workspace kwin nvidia-utils xdg-desktop-portal xdg-desktop-portal-kde xdg-desktop-portal-gtk`、`clang --version`、`/proc/driver/nvidia/version`。显示 UUID 已从 JSON 删除。

显示模式以实际采集记录为准；120 Hz已按用户2026-10-11要求改为非优先、非强制。建工程前没有应用和帧轨迹，不能得出流畅度结论；后续实测见性能基线。Portal 包已安装也不能证明文件选择、安全存储或壁纸成功。

## 依赖锁定及验证

2026-10-10 通过官方 npm 注册表 `npm view` 核对版本、engines 与 peerDependencies；精确直接依赖见 `package.json`，完整 npm 解析树与完整性值见 `package-lock.json`。

| 依赖 | 原型版本 | 验证 |
| --- | --- | --- |
| Svelte | 5.57.2 | 编译含 TypeScript、`$state`、点击事件的最小组件成功，无警告 |
| Vite | 8.3.4 | CLI 运行成功 |
| Svelte Vite plugin | 7.3.1 | peer 要求 Vite ^8、Svelte ^5.46.4；`npm ls` 无冲突；完整集成构建留待 M0-04 |
| TypeScript | 7.0.2 | CLI 运行成功，尚无应用源码可做类型检查 |
| Tauri JS API／CLI | 2.12.2／2.12.1 | CLI 运行成功；未验证 IPC 或 Rust 构建 |
| Tauri Rust／tauri-build | 候选 2.12.2／2.7.1 | [tauri 发布页](https://docs.rs/crate/tauri/2.12.2)、[tauri-build 发布页](https://docs.rs/crate/tauri-build/2.7.1) 已核对；尚无 Cargo 清单、锁文件或编译证据，不算锁定完成 |

已执行 `npm install --package-lock-only --ignore-scripts --no-audit --no-fund` 和 `npm ci --ignore-scripts --no-audit --no-fund`，后者安装 44 个包。使用 `--ignore-scripts` 安装后，Svelte 编译器、Vite、TypeScript、Tauri CLI 均可运行。尚未执行应用构建或依赖漏洞审计。

网络边界：沙箱 npm 请求返回 EAI_AGAIN，按工具审批联网后解析与安装成功；crates.io 元数据接口返回 403。docs.rs 只能证明发布版本，不能代替本机 Cargo 解析。

## 可重复采集

```bash
npm run env:baseline
python3 scripts/collect_environment.py --display
```

基础采集仅需 Python 3 标准库；缺失工具输出 `missing`，失败和超时分别记录，不冒充成功。每条命令限时 10 秒，不联网、不安装、不修改显示设置，也不读取凭据或全量环境变量。`--display` 仅在 KDE 调用 kscreen-doctor；沙箱无法读取桌面会话时须用正常工具审批，不调整安全配置。

Mac 分支采集系统版本、架构、Xcode 与 SDK，尚未经 Mac 实机执行；GNOME／Mac 的实际显示模式需另附平台记录。

## 未完成的验收

- Rust 工具链版本、Cargo 传递依赖锁与 Linux 编译需在 M0-04 建工程前补齐；Tauri Linux 系统前置要求参考 [官方前置文档](https://v2.tauri.app/start/prerequisites/)。
- Flatpak SDK／runtime 选择、离线源与构建在 M0-05 验证，目前仅记录已有 runtime，未锁发行 runtime。
- GNOME 与 Apple Silicon macOS 26+ 缺实机环境，基准与构建工具没有验证。

M0-02 保持未勾选：Linux 基准、开发 ID 和 npm 原型依赖已落地，跨平台基准与 Rust 完整锁定尚未满足。

## M0-04 推进（2026-10-10）

- 已下载 Rust 官方稳定版本清单，实际稳定版为 `1.99.0 (b940084d7 2026-09-28)`；安装器 `rustup-init 1.29.1` 经官方 SHA-256 校验后安装。`scripts/setup-rust.sh` 固定相同安装器及工具链版本；Linux 安装路径已验证，Mac 分支待实机。
- `CARGO_HOME=.tools/cargo`、`RUSTUP_HOME=.tools/rustup`、`CARGO_TARGET_DIR=.tools/target`。通过 `scripts/project-env.sh` 执行 Rust／Tauri；只在子进程修改 PATH，不设置共享 rustup 默认版本，不修改 shell 配置。
- 已生成 `src-tauri/Cargo.lock`，Tauri `2.12.2`／tauri-build `2.7.1`，HTTP 使用 reqwest `0.12.28`＋rustls；SQLite、安全存储和 Portal 尚未引入。
- TypeScript 初始 `7.0.2` 与 svelte-check `4.7.6` 的 peer 范围不兼容，已改为 `6.0.3`；补齐 `@types/node 26.6.5` 与 `ESNext.Disposable` 类型库。没有使用强制依赖解析或跳过类型检查。
- 本轮使用已有系统 Node/npm、Python 3、GTK/WebKitGTK 与 C 工具；没有系统包安装／升级。前两次 npm 元数据查询／失败的安装曾使用默认共享 npm 缓存与日志目录；后续 npm 下载均指定 `.tools/npm-cache`。未安装共享 npm 包，不删除共享缓存。
- 原生 Linux Release、9 项离线测试、类型检查和 Clippy 通过；KDE WebView 使用 `WEBKIT_DISABLE_DMABUF_RENDERER=1` 的当前进程兼容变量，离线／实时图片链路通过。默认渲染曾出现 GBM 错误，不代表 GPU 或高刷验收通过。依据：[Tauri Linux 图形问题](https://v2.tauri.app/develop/debug/linux-graphics/)。
- 自动化 WebView 测试使用 `.tools/runtime/{cache,data,config}`，由当前进程的 XDG 环境变量指定。未写入宿主应用配置或修改驱动。常规用户启动可能按 Tauri 默认路径写入本机应用运行数据。
- `.github/workflows/check.yml` 配套 Linux／macOS 构建，action SHA 经 GitHub 官方 refs API 核验；完成本节原型时尚未推送或运行，后续已上传并触发 CI，见 [Git 进度记录](GIT_PROGRESS.md)。CI 系统库安装只限 GitHub 临时 runner。

保留 `.tools` 用于继续开发。安装后采样：Rust 工具链约 617 MiB、Cargo 安装／源缓存约 250 MiB、npm 专用缓存约 38 MiB，debug＋Release 构建约 6.2 GiB（后续构建可能变化）。安装器下载与运行测试数据也在 `.tools` 内，全部被 Git 忽略。无需恢复宿主工具链或系统包。

清理构建产物可执行 `npm run rust -- clean --manifest-path src-tauri/Cargo.toml`；彻底停用时确认 `.tools` 仍归本项目所有再删除该目录及 `node_modules`／`dist`，不要清理共享 rustup、npm 缓存或源站下载数据。当前为了继续开发未清除已安装的专用环境。

可重复安装、检查和运行命令见 [README](../README.md)，结果与限制见 [原型验证](validation/m0-prototype-2026-10-10.md)。跨平台基准及最小安装包仍不满足 M0-02／M0-05 完整验收。

### 双路径基础依赖（2026-10-10）

网页 DOM 解析使用 `dom_query = 0.28.0`，禁用该直接依赖的默认特性。此版本已在 Tauri 传递依赖缓存中，新增直接声明后离线解析 Cargo 锁和编译成功，未安装额外宿主依赖。使用方式核对 [dom_query 官方 API 文档](https://docs.rs/dom_query/0.28.0/dom_query/)；依赖许可 MIT，不复制上游源码或站点脚本。

API／网页共用 2 个阻塞解析额度；额度移动到工作线程内，调用方取消不会提前释放尚未完成的解析额度。真实网页探测临时内容位于 `.tools/probes`，脱敏夹具与结果生成后清理；保留项目工具链与构建缓存供继续开发。详见 [双路径验证](validation/dual-path-2026-10-10.md)。

### SQLite 存储依赖（2026-10-10）

M1-02 新增 rusqlite 0.40.2（关闭默认特性，启用 bundled），Cargo 锁固定 libsqlite3-sys 0.38.2；捆绑 SQLite 头文件版本 3.53.2。使用既有项目 C 编译器，将库编入项目产物，不安装／替换宿主 SQLite。驱动及绑定 crate 的许可声明均为 MIT，发行前仍需汇总全部捆绑源码许可。参考 [固定版本特性](https://docs.rs/crate/rusqlite/0.40.2/features)。

项目 Cargo 下载与锁文件更新已通过工具审批，内容仅在 `.tools/cargo`；首次 fetch 还下载了已有锁文件中此前缺少的跨平台依赖，不代表这些平台已经构建。最终直接依赖关闭默认特性，未启用 wasm 或语句缓存特性。运行验证保留 `.tools/runtime/storage-m1-PJJsMN`，包含专用 XDG 目录与 Safe 设置测试数据库；后续继续使用，清理时仅处理该项目所有的测试目录。存储线程、路径与恢复边界见 [存储验证](validation/storage-2026-10-10.md)。

### 预览缓存回归（2026-10-11）

有界内存 LRU 未增加依赖，继续使用现有锁文件和项目工具链；49 项 Rust 离线测试、前端检查／构建、严格 Clippy、Linux 原生 Release 和 KDE 千条离线 WebView 回归通过。专用运行目录 `.tools/runtime/preview-cache-2026-10-11/{cache,data,config}` 保留供后续回归；仅当前进程指定 XDG 路径和既有 NVIDIA 兼容变量，没有宿主包安装或系统配置修改。退出进程后预览 LRU 释放，不产生图片磁盘缓存。清理时先确认目录仍归本项目测试所有，再仅移除该测试目录；既有运行数据与共享缓存继续保留。预算和验收边界见[缓存验证](validation/preview-cache-2026-10-11.md)。

同日后续租约取消回归也复用相同依赖；56 项 Rust 测试、3 项网格和 4 项生命周期测试通过，KDE 千条离线 WebView 已确认离屏租约释放／重新挂载。另保留专用 `.tools/runtime/preview-lease-2026-10-11/{cache,data,config}`，清理原则与上文一致，无新增宿主变更。方法、初次测试失败原因及后续边界见[生命周期验证](validation/preview-cancellation-2026-10-11.md)。

同日优先级调度推进无新增依赖；64 项 Rust 测试、3 项网格／4 项生命周期测试、静态检查与 KDE 离线优先级连接回归通过。新增保留 `.tools/runtime/preview-priority-2026-10-11/{cache,data,config}` 供回归，继续只使用进程级 XDG 和 NVIDIA 兼容变量；清理时仅处理确认归项目测试所有的目录。调度参数与验证边界见[优先级记录](validation/preview-priority-2026-10-11.md)。

同日有界解码推进继续复用相同依赖；12 项预览、3 项网格、64 项 Rust 测试及静态检查通过，KDE 千条离线 WebView 已确认显式解码／分批显示。新增保留 `.tools/runtime/preview-decode-2026-10-11/{cache,data,config}` 供回归，清理原则与上文一致，无宿主修改。任务上限与原生解码取消边界见[解码记录](validation/preview-decode-2026-10-11.md)。

同日跨标识去重复用既有 std／Tokio／锁文件，74 项 Rust 离线测试、15 项前端测试及静态检查通过。无新增运行数据目录、依赖安装、宿主配置修改或源站探测；共享读取仅保留活动需求与有界弱引用，不持久化图片。取消／优先级和验证边界见[去重记录](validation/preview-dedup-2026-10-11.md)。

### 磁盘预览缓存（2026-10-11）

新增直接依赖 `sha2 = 0.10.9`（MIT OR Apache-2.0）；版本、官方源码与依赖已在本项目 Cargo 缓存／锁文件中，读取缓存中的用法文档及许可后离线更新应用依赖引用，未下载或安装宿主／共享包。继续使用既有 bundled rusqlite，新增缓存索引版本不改变业务数据库迁移。

89 项 Rust 测试、15 项前端测试、严格 Clippy／格式／类型检查及 Linux Release 构建通过。KDE／Wayland 的清理入口与千条网格回归通过；新增保留 `.tools/runtime/preview-disk-2026-10-11/{cache,data,config}`，仅进程级 XDG 和 NVIDIA 兼容变量，没有宿主配置修改。缓存索引位于该 cache 目录的 `io.github.ChasYuan.animewallpaper/previews-v1/`；GUI 使用自绘离线占位图，本轮无真实 CDN 请求。临时 Rust 测试目录由测试在 `/tmp` 专属命名范围创建并清理；没有清理既有应用数据或共享缓存。

常规应用使用 Tauri 解析的应用缓存目录，预览清理入口只处理 `previews-v1` 索引及受控命名文件。开发回归目录继续保留，清理时先确认归属，再仅移除该项目测试目录；不删除业务数据库、下载、收藏或当前壁纸。详细预算、取消／恢复限制和初次 GUI 报告契约修复见[磁盘验证](validation/preview-disk-2026-10-11.md)。
