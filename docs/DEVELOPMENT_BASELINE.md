# 开发环境、工具链与数据目录

整理基准：2026-10-12。当前优先本机原生试用，跨发行版AppImage／GNOME／Mac后移。此文件给出继续开发的环境与恢复边界，不重复逐轮验证；原始安装／版本经过见[历史快照](history/README.md)，验证见[索引](validation/README.md)。

## 已有本机基准

以下桌面／系统值来自2026-10-10采集及2026-10-11性能记录，不是本次重新采集，复验时要记录实际值。

| 项 | 已有证据 |
| --- | --- |
| 系统／架构 | CachyOS rolling、Linux7.2.9-1-cachyos、x86_64 |
| CPU／内存 | Ryzenx86_64 CPU、8核16线程、约32GiB |
| 桌面／GPU | KDE Plasma／KWin6.7.5、Wayland＋Xwayland、Desktop GPU、NVIDIAnvidia-driver |
| 显示 | 3840×2160@160Hz、缩放1.5、VRR Never、HDR关；没有更改显示模式 |
| GUI运行库 | GTK3.24.52、WebKitGTK／JSC2.54.1，libsoup3.8.0、OpenSSL3.6.5、librsvg2.63.2 |
| C工具 | GCC16.2.1、Clang23.1.1、make／pkg-config |
| 桌面服务 | Portal1.22.1、KDE backend6.7.5／GTK backend1.15.3已安装；不证明目录／安全存储已验收 |
| 最新可见性记录 | 2026-10-12 KDE锁屏；沙箱会话不可访问时返回unknown，不视为可见 |
| GNOME／Mac／AppImage | 无本项目实包／实机验收；长期目标保留，不是当前试用前置 |

原始[KDE JSON](validation/linux-kde-2026-10-10.json)、[性能场景](validation/performance-2026-10-11.md)、[桌面前置诊断](validation/preview-cache-live-2026-10-12.md)。

## 当前项目锁定版本

| 工具／依赖 | 版本与来源 |
| --- | --- |
| Node／npm | 26.11.1／12.2.0；.node-version、package.json |
| Rust／安装器 | 工具链1.99.0＋rustfmt／clippy，rustup-init1.29.1；rust-toolchain.toml、setup-rust.sh |
| Svelte／TypeScript／Vite | 5.57.2／6.0.3／8.3.4；package.json／package-lock.json |
| svelte-check／Svelte Vite plugin | 4.7.6／7.3.1 |
| Tauri JS API／CLI | 2.12.2／2.12.1 |
| Tauri Rust／tauri-build | 2.12.2／2.7.1；Cargo.toml／Cargo.lock |
| HTTP | reqwest0.12.28＋rustls；具体传递版本以Cargo.lock为准 |
| SQLite | rusqlite0.40.2 bundled；libsqlite3-sys0.38.2、既有头文件3.53.2记录，不改系统SQLite |
| DOM／摘要 | dom_query0.28.0（默认特性关闭）／sha2 0.10.9 |
| Python／图标 | 测量脚本用系统Python3标准库；图标派生复用已有ImageMagick＋本地TauriCLI |

初始TypeScript7.0.2不兼容svelte-check，已调整为6.0.3；“缺Rust／尚无Cargo锁／尚未引入SQLite”等旧说法只保留在快照，不能继续指导安装。本机原生Release与类型检查已有记录；完整漏洞／依赖许可证清单仍需M5。

## 安装与日常运行

优先复用已有兼容环境。以下是新环境准备命令，不要求每轮执行，也不授予系统安装权限：

~~~bash
npm_config_cache="$PWD/.tools/npm-cache" npm ci --ignore-scripts --no-audit --no-fund
bash scripts/setup-rust.sh
npm run rust -- fetch --locked --manifest-path src-tauri/Cargo.toml
~~~

安装器脚本仅适用Linux x86_64或Darwin arm64；下载固定版本并SHA校验，写项目.tools、no-modify-path，Mac安装分支未实机验证。缺GTK／WebKit等原生库时先复用兼容宿主或隔离构建环境，不为本项目擅自更换系统库。

日常命令与按改动检查见[README](../README.md)；Rust／Tauri由scripts/project-env.sh设置项目CARGO_HOME／RUSTUP_HOME／TARGET和子进程PATH，不改共享rustup默认、shell或系统配置。Node依赖／CLI在node_modules，禁止全局安装开发依赖。

已有记录显示系统Node/npm／Python／GTK／C工具被复用，无本项目系统包升级。初期npm查询／失败安装曾用默认共享缓存／日志，后续下载指定项目缓存；不将这一外部写入忽略，也不删除共享缓存。GitHub runner的系统包安装仅临时CI环境。

## 目录、归属与恢复

| 目录 | 用途与处理 |
| --- | --- |
| node_modules、dist、.vite | 本项目依赖／前端产物，忽略Git；按需重建 |
| .tools/cargo、.tools/rustup、.tools/downloads、.tools/npm-cache | 专属工具／源缓存／校验安装器，继续开发保留 |
| .tools/target | Rust构建；普通Release为release/anime-wallpaper，smoke构建可能替换同路径 |
| .tools/runtime/<批次> | 诊断日志、测试副本、专属XDG数据／图片缓存；归属／恢复／清理要求见对应报告 |
| .tools/trial-data/{data,config,cache} | 仓库试用启动器数据，持久保留，不能当作可丢弃测试缓存 |
| .tools/trials/<快照>/runtime | 快照试用用户数据，与仓库启动器分开；更新程序保留runtime |
| 常规Tauri应用数据／缓存目录 | 内部ID io.github.ChasYuan.animewallpaper；真实用户业务数据，不随工具／试用清理删除 |
| src-tauri/migrations、Cargo.lock、package-lock.json、脚本 | 可复现配置，纳入Git；数据库、秘密、工具二进制、图片正文不提交 |

历史占用采样为Rust约617MiB、Cargo约250MiB、npm缓存约38MiB、构建约6.2GiB；不是当前磁盘总量。当前为继续开发保留环境，没有宿主变更需恢复，也不能据此声称宿主全面检查／恢复。

只清理确认归本项目创建且不再需要的目录。构建清理可用：

~~~bash
npm run rust -- clean --manifest-path src-tauri/Cargo.toml
~~~

该命令会移除当前Release，试用前需重建；不删试用数据、已有工具或共享缓存。完全停用前核对.tools内每项归属和业务数据，不盲目rm整个目录，不全局自动卸载。具体批次临时文件／残留已记录在验证报告，本次整理不清理运行资源。

## 可见验证、性能与测试构建

~~~bash
npm run env:baseline
python3 scripts/collect_environment.py --display
python3 scripts/check_desktop.py
~~~

环境采集只读、不安装、不改显示；显示采集在KDE用kscreen-doctor，Mac分支待实机。前置退出0=确认未锁屏（仍需窗口实际可见），2=锁屏，3=未知；沙箱权限不足按工具审批，不修改安全设置。

本机默认图形路径曾报GBM缓冲错误。已用进程级WEBKIT_DISABLE_DMABUF_RENDERER=1，试用另用GDK_BACKEND=x11；这是兼容路径，不证明GPU加速或性能通过。依据沿用[Tauri图形说明](https://v2.tauri.app/develop/debug/linux-graphics/)，本次未新查运行时。

测试构建和正常产物必须区分：

~~~bash
npm run tauri -- build --no-bundle --features smoke-test -- --locked --offline
# 已确认可见时，刷新率填实际值，output必须是全新批次：
python3 scripts/measure_performance.py --output .tools/runtime/performance-<新批次> --refresh-hz <实际Hz>
# 此场景仅验证真实预览冷热路径，允许hidden，不替代可见网格：
python3 scripts/measure_preview_cache.py --output .tools/runtime/preview-cache-<新批次>
# 验证后恢复普通Release，避免试用运行自动退出／诊断IPC版本：
npm run tauri -- build --no-bundle -- --locked --offline
~~~

各脚本参数、数据范围、前置与结果按[性能](validation/performance-2026-10-11.md)、[真实缓存](validation/preview-cache-live-2026-10-12.md)等报告；已有诊断批次不覆盖。完整Rust／静态检查、CI配置与远端结果是不同证据，见[Git记录](GIT_PROGRESS.md)。
