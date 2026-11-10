# 开发环境、工具链与数据目录

整理基准：2026-10-12。日常优先本机原生试用；2026-10-31 按用户要求新增隔离 AppImage 构建，GNOME／Mac 完整实机验收仍后移。此文件给出继续开发的环境与恢复边界，不重复逐轮验证；原始安装／版本经过见[历史快照](history/README.md)，验证见[索引](validation/README.md)。

## 当前工具与本轮清理（2026-11-05）

当前使用项目专用Node／npm、Rust工具链与依赖缓存，源码入口为统一Electron；现行命令见[开发指南](DEVELOPMENT.md)。旧Tauri／WebKit测量、阶段包、glib补丁、容器构建和单次发布工具已退役，专属Pillow测试环境／缓存不再需要。下方按日期保留的安装、外部变更与恢复证据属于历史，旧脚本路径可能已删除，不作为现行操作手册。

清理范围和保护项见[本轮记录](validation/retired-tools-cleanup-2026-11-05.json)。本轮不安装／卸载宿主软件，不修改全局环境或钱包；保留现用项目工具链、当前AppImage、业务数据和必要检查点。

## 当前环境边界（2026-11-01）

正式基线已为1.0.3 Linux AppImage；下方1.0.1构建段及日期测量段保留当时方法，不表示当前版本或必跑清单。日常检查按[开发指南](DEVELOPMENT.md#按改动运行检查)选择，当前程序见[STATUS](../STATUS.md)。

Konachan当前普通候选使用本机已有`/usr/lib/electron43/electron`，由试用启动器为Rust设置宿主路径；未安装新运行时。现有主界面仍是Tauri／WebKit。2026-11-02已确定未来统一Electron主界面与双站会话，本轮尚未执行；该宿主尚未随正式AppImage分发，不能将主机路径或Tauri构建通过当可分发结论。后续继续使用项目专属目录／隔离构建，复用已有43.8.6随包准备，不擅自安装或更换宿主共享包；现有环境保留到替代完成，清理按实际依赖归属，任务见[TODO](../TODO.md#当前待办)。

用户已接受现有5分钟采样，不再自动启动本页长期性能场景作为Konachan上线门槛；诊断工具按实际问题选用，保留原证据范围。

## CI Python测试环境（2026-11-03）

CI修复本轮只在项目`.tools/ci-python/`新建Python3.14.8 venv，安装官方PyPI的Pillow13.0.0 Linux x86_64 wheel；venv约35MiB，下载缓存`.tools/pip-cache/`约7.3MiB。依赖版本见[`requirements-ci.txt`](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/scripts/requirements-ci.txt)，安装／检查命令见[开发指南](DEVELOPMENT.md#按改动运行检查)。venv禁用系统及用户包目录，Pillow导入位置已经核对属于venv；系统Python／Pillow仍为原版本和路径，没有系统包、共享Python或shell配置变更。没有执行GitHub工作流中的宿主`apt`步骤。

保留该项目venv和缓存供后续CI问题复现；两者均由`.tools/`忽略。停止使用此venv的检查进程后，可仅删除本项目新建的`.tools/ci-python/`和`.tools/pip-cache/`清理；不处理系统Pillow、已有Rust／Node环境或其他共享缓存。当前Linux本地完整19组通过，不能代替GitHub Ubuntu runner重跑；远端失败和修复范围见[CI记录](validation/ci-environment-2026-11-03.json)。

## AppImage 1.0.1 隔离构建（2026-10-31）

使用已有 `/usr/bin/podman`，通过 `scripts/appimage/podman.sh` 将 rootless 镜像、运行目录、临时目录全部限定在 `.tools/appimage-build/`；未安装或替换宿主系统包、共享工具链或桌面库。只把项目工作副本挂载为容器 `/workspace`，无宿主 home 或容器引擎 socket 挂载。构建工具复用项目 Node 26.11.1、npm 12.2.0、Rust 1.99.0 及离线缓存；Rust 使用 x86-64 通用 CPU 目标。

Ubuntu 22.04 与 Alpine 3.21 基础镜像使用 Containerfile 中的固定摘要，实际安装包版本、构建日志和镜像身份保存于 `.tools/appimage-build/`。GTK 3.24.52 关闭 Tracker，AppImage runtime 从固定提交及匹配源包构建。应用编译／测试用 `--network=none --userns=keep-id`，源码下载单独联网；Xvfb 测试加 `--init`，不关闭 WebKit 沙箱。步骤和源码重建说明见 [构建说明](../scripts/appimage/README.md)。

正式交付与源码保留在 `releases/1.0.1/`；构建缓存保留用于后续维护。清理时只删除已确认属于本项目的 `.tools/appimage-build/` 内容，先保留正式版本及需要的原始证据；不要运行全局容器清理或删除原有 `.tools/cargo`／`.tools/rustup`、旧包、试用数据。没有宿主配置变更需要恢复。

2026-10-14导航优化：版本表与桌面表各保留实际采集日期，本次没有重新采集或安装。已有环境的日常迭代直接用[README检查选择表](DEVELOPMENT.md#按改动运行检查)；缺工具或环境变化才读安装段，GUI／性能交付才读测量段，清理／停用才读归属恢复段。以下候选场景和诊断参数不构成每轮必跑清单，当前任务从[TODO当前待办](../TODO.md#当前待办)选择。

## 2026-10-28旧验证产物清理

按用户要求整理当前开发状态，移除134份历史ELF测试程序副本（`anime-wallpaper-smoke`、`test-lib`、`download-transport-tests`、`file-writer-test`），保留最新path-whitespace固定smoke；26个无runtime的旧阶段包解压目录逐文件与对应压缩归档核对一致后移除。`.tools/runtime`与`.tools/trials`的`du -s -B1`合计减少47535710208字节（约44.27GiB）；文件明细、大小／时间与归档摘要在`.tools/cleanup/development-state-2026-10-28.json`，仅本机保存。

全部阶段包压缩归档、E／D和带runtime的旧搜索包、受控写回a／b／c、普通Release、试用数据、隔离测试数据库／图片、报告、源码副本、截图及许可材料保留。Rust target（约111GiB）、工具链和依赖缓存未清，避免下轮全量重编译；runtime剩余约16GiB含数据库与证据，不按日期整目录删除。

旧验证报告中的程序路径／摘要继续表示当时被测身份，不再保证可执行文件仍在。复测应按相应工具说明重新构建到新目录，使用新批次记录；当前源码不能复现旧二进制的逐字节身份。旧阶段包需要时从保留归档解压到新目录，不覆盖E／D或既有runtime。当前产物与下一项任务只见[TODO当前待办](../TODO.md#当前待办)。

## 2026-11-04构建缓存清理

按用户清理空间的要求，移除项目Rust debug增量缓存、debug／release的examples构建产物，以及AppImage工作副本中的release/examples；另移除debug/deps下294份哈希命名ELF构建产物及24份链接临时文件。未清理依赖库、工具链、普通顶层程序、正式包、回退候选、源码快照、诊断证据或业务数据；后续相关测试／探测需要重新编译或链接。

删除项按目录项统计约252.32GiB，仓库可读取范围的du占用从约326GiB降至75GiB；文件系统可用空间实际增加约127GiB，从约233GiB升至360GiB。目录统计与实际释放分别记录，不把两者视为等值。AppImage容器层少数受权限保护目录未计入du，未调整权限或清理容器存储。

清理前后Git状态一致，已保留的顶层构建程序大小和修改时间一致。路径明细和空间测量保存在本机`.tools/cleanup/disk-space-2026-11-04.json`、`disk-space-deps-2026-11-04.json`；本次不重新构建以免立即生成已清缓存。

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
| 最近已记录可见性 | 2026-10-13已有KDE可见WebView性能／布局／快照两阶段证据；属于当时Xwayland兼容路径，不保证当前桌面解锁。新GUI验收前定向检查；沙箱会话不可访问时返回unknown |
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
| 图片解码 | image0.25.10，仅JPEG／PNG；新增传递依赖锁定在Cargo.lock，许可见[声明](THIRD_PARTY_NOTICES.md) |
| HTTP | reqwest0.12.28＋rustls；具体传递版本以Cargo.lock为准 |
| SQLite | rusqlite0.40.2 bundled；libsqlite3-sys0.38.2、既有头文件3.53.2记录，不改系统SQLite |
| DOM／摘要 | dom_query0.28.0（默认特性关闭）／sha2 0.10.9 |
| 自有敏感缓冲区清理 | zeroize1.9.1；身份检查实验直接依赖，复用原Cargo锁与专属缓存中的版本，不保证WebView／IPC／HTTP库全部内存副本清除 |
| Python／图标 | 测量脚本用系统Python3标准库；图标派生复用已有ImageMagick＋本地TauriCLI |

初始TypeScript7.0.2不兼容svelte-check，已调整为6.0.3；“缺Rust／尚无Cargo锁／尚未引入SQLite”等旧说法只保留在快照，不能继续指导安装。本机原生Release与类型检查已有记录；Linux Rust与npm许可证原声明清单已生成，见[依赖清单](DEPENDENCY_LICENSES.md)。完整许可全文、系统库／其他目标增量、发行选择及漏洞审视仍需M5。

## 安装与日常运行

2026-10-28定向核对发现宿主已为Node26.12.1／npm12.2.1，早期本轮检查实际复用该版本。现已从Node官方固定档案下载26.11.1（SHA256 `3883bfc73f9a680ca4eab04b196068aaaab1373ffa77d8fc1a4408222495b651`，与官方SHASUMS相符），从npm官方注册表下载12.2.0并校验其SHA512 integrity；均安全解压到项目专属目录，不运行安装脚本、不修改宿主。Node档案自带npm11.20.0，因此另保留`.tools/npm-12.2.0`，不把自带版本当作指定版本。安装回执在`.tools/runtime/pinned-node-2026-10-28/installation.json`。

本机继续开发时，在仓库根目录的当前shell中先执行以下命令，使Node、npm及其构建子进程使用指定版本；不写shell配置：

~~~bash
export PATH="$PWD/.tools/pinned-node-bin:$PATH"
export npm_config_cache="$PWD/.tools/npm-cache"
node --version
npm --version
~~~

该目录的node／npm／npx是分别指向本项目官方Node二进制及独立npm CLI的相对符号链接，未调用npm包中依赖安装布局的shell包装器。匹配26.11.1／12.2.0的完整离线16组通过，另内存重建前端与现有三份dist逐字节一致；不因此重做Rust或原生矩阵，不代表最终普通包已绑定。保留`.tools/node-v26.11.1-linux-x64`、`.tools/npm-12.2.0`、`.tools/pinned-node-bin`及对应下载供后续复用；清理时只删除这三个本项目目录和`.tools/downloads/node-v26.11.1-linux-x64.tar.xz`、`npm-12.2.0.tgz`，不处理宿主或共享工具。原始报告与回执继续保留。

优先复用已有兼容环境。以下是新环境准备命令，不要求每轮执行，也不授予系统安装权限：

~~~bash
npm_config_cache="$PWD/.tools/npm-cache" npm ci --ignore-scripts --no-audit --no-fund
bash scripts/setup-rust.sh
npm run rust -- fetch --locked --manifest-path backend/Cargo.toml
~~~

安装器脚本仅适用Linux x86_64或Darwin arm64；下载固定版本并SHA校验，写项目.tools、no-modify-path，Mac安装分支未实机验证。缺GTK／WebKit等原生库时先复用兼容宿主或隔离构建环境，不为本项目擅自更换系统库。

日常命令与按改动检查见[README](../README.md)；Rust／Tauri由scripts/project-env.sh设置项目CARGO_HOME／RUSTUP_HOME／TARGET和子进程PATH，不改共享rustup默认、shell或系统配置。Node依赖／CLI在node_modules，禁止全局安装开发依赖。

2026-10-16安全依赖接续：仅下载rustls0.23.46到`.tools/cargo`并更新锁，GTK3继续使用既有0.18绑定；glib原发布包按SHA核对后在`backend/vendor/glib`保留121个原文件，仅回移上游两行out-pointer修复。来源、原文件摘要与MIT原文见[补丁说明](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/backend/vendor/README.md)，无宿主／共享依赖或桌面运行库变更。`python3 scripts/verify_vendor.py`为可复现完整性核对；其`--archive`参数可额外绑定原始`.crate`。离线许可／OSV工具校验该副本，仍查询原glib版本并明确保留本地补丁字段；不能由path来源而跳过漏洞查询。

已有记录显示系统Node/npm／Python／GTK／C工具被复用，无本项目系统包升级。初期npm查询／失败安装曾用默认共享缓存／日志，后续下载指定项目缓存；不将这一外部写入忽略，也不删除共享缓存。GitHub runner的系统包安装仅临时CI环境。

## 目录、归属与恢复

| 目录 | 用途与处理 |
| --- | --- |
| node_modules、dist、.vite | 本项目依赖／前端产物，忽略Git；按需重建 |
| .tools/cargo、.tools/rustup、.tools/downloads、.tools/npm-cache | 专属工具／源缓存／校验安装器，继续开发保留 |
| 应用数据目录下saved-previews | 013–014下载任务对应的持久预览／Sample文件；不属于缓存，清缓存／试用工具清理不删除 |
| .tools/target | Rust构建；普通Release为release/anime-wallpaper，smoke构建可能替换同路径 |
| .tools/runtime/<批次> | 诊断日志、测试副本、专属XDG数据／图片缓存；归属／恢复／清理要求见对应报告 |
| .tools/trial-data/{data,config,cache} | 仓库试用启动器数据，持久保留，不能当作可丢弃测试缓存 |
| .tools/manual/2026-10-30/downloads | 本批原生目录选择与真实预览保存文件；与下载记录绑定，保留，不按临时缓存清理 |
| .tools/trials/<快照>/runtime | 快照试用用户数据，与仓库启动器分开；更新程序保留runtime |
| .tools/account-write/<批次> | 本机受控非smoke程序、固定图片清单与专用启动器；不是普通阶段包。--check不创建业务目录；具体写回获授权后才可启动独立runtime，不能作为临时测试数据随意清理 |
| 常规Tauri应用数据／缓存目录 | 内部ID io.github.ChasYuan.animewallpaper；真实用户业务数据，不随工具／试用清理删除 |
| backend/migrations、Cargo.lock、package-lock.json、脚本 | 可复现配置，纳入Git；数据库、秘密、工具二进制、图片正文不提交 |

历史占用采样为Rust约617MiB、Cargo约250MiB、npm缓存约38MiB、构建约6.2GiB；不是当前磁盘总量。当前为继续开发保留环境，没有宿主变更需恢复，也不能据此声称宿主全面检查／恢复。

只清理确认归本项目创建且不再需要的目录。构建清理可用：

~~~bash
npm run rust -- clean --manifest-path backend/Cargo.toml
~~~

该命令会移除当前Release，试用前需重建；不删试用数据、已有工具或共享缓存。完全停用前核对.tools内每项归属和业务数据，不盲目rm整个目录，不全局自动卸载。具体批次临时文件／残留已记录在验证报告，本次整理不清理运行资源。

### 本地恢复与历史工具前检

2026-10-27的下载／启动恢复和大整数历史工具在运行前检查专用smoke协议、程序大小与复制摘要，输出必须是项目`.tools/runtime/`下尚不存在的直属批次目录。普通Release或缺少对应协议的旧smoke会被拒绝；不要用普通程序重试，也不要复用已有批次覆盖证据。Cargo测试可能改写共享debug程序，完整Rust检查结束后再构建并固定专用smoke副本；后续运行从该副本读取，不能根据共享路径名判断身份。debug构建仍需项目Vite服务，桌面预检须可确认解锁；受沙箱限制返回unknown时不能算可见运行通过。

`measure_history_integer.py`只在自己的全新XDG内先生成25条查询／25条查看夹具，进程退出后修改该夹具的ID，再通过真实IPC／界面分页和两次重启审计原数字SQLite快照。不得指向日常数据库，输出也不能指向试用包runtime。仅在历史协议变化或相关回归需要时运行：

~~~bash
python3 scripts/measure_history_integer.py --binary .tools/runtime/<固定smoke批次>/anime-wallpaper-smoke --output .tools/runtime/history-integer-<新批次>
~~~

尖括号为需替换的路径占位，不能直接复制执行。本轮固定程序和成功批次见[历史无损整数证据](validation/history-list-states-2026-10-19.json)的`integer_wire_2026_10_27`；恢复工具误用与修复见[备份来源证据](validation/backup-list-partial-2026-10-19.json)。这类合成输入和专属数据检查不替代实体输入、普通Release日常使用或跨平台验收。

## 可见验证、性能与测试构建

以下为场景入口，不是每轮必跑清单。环境未变化时复用已记录工具链；性能测量需记录本批实际显示模式与运行环境，可见验证仍需当批桌面前置检查。日常检查选择见 [README](DEVELOPMENT.md#按改动运行检查)。

测量前写清假设、单变量、匹配对照、判断与停止条件，检查脚本当前参数和已有报告；先短验方法与覆盖，必要时再长验。相同构建／采样器／列表／视口／后端与独立数据目录用于可比较对照，不混用不同批次推因果。2026-10-14异步缓存清除完成及unique／stable-offline对照已完成且未证实改善，后文保留复现方法，不作为默认接续动作。记录原始数据和代码／采样器来源，业务终态、资源释放、输入和呈现分别验收。

~~~bash
npm run env:baseline
python3 scripts/collect_environment.py --display
python3 scripts/check_desktop.py
~~~

环境采集只读、不安装、不改显示；显示采集在KDE用kscreen-doctor，Mac分支待实机。前置退出0=确认未锁屏（仍需窗口实际可见），2=锁屏，3=未知；沙箱权限不足按工具审批，不修改安全设置。

本机默认图形路径曾报GBM缓冲错误。已用进程级WEBKIT_DISABLE_DMABUF_RENDERER=1，试用另用GDK_BACKEND=x11；这是兼容路径，不证明GPU加速或性能通过。依据沿用[Tauri图形说明](https://v2.tauri.app/develop/debug/linux-graphics/)，本次未新查运行时。

测试构建和正常产物必须区分：

受控写回另用`account-write`＋命令级`VITE_ACCOUNT_WRITE=1`构建；正式准备须经Tauri入口同步重建前端。`prepare_account_write.py --binary ... --output .tools/account-write/<全新批次> --post-id ...`仅复制到独立目录并核对身份／非smoke／前端开关声明，V2还要求可恢复的0→3／3→0；其父目录须预先在项目内建立。专用`run.py --check`不启动业务目录；`--enable-controlled-session`只在具体记录写回已授权后使用，数据固定在本批runtime。当前C与范围见TRIAL，a／b旧V1快照已移除执行权限并由新启动器拒绝。特殊构建会暂占默认Release路径，准备后须恢复普通构建；不替换普通E／D或复制日常数据，不因每轮迭代重建受控材料。

当前两种构建共用 `.tools/target/release/anime-wallpaper`，恢复普通产物只在测试构建覆盖该路径后需要；未启用测试特性的普通离线迭代无需例行构建／恢复。后续如分离测试 target 与启动路径，应同时调整测量脚本和试用入口；本轮未改动这些路径。

2026-10-27保存搜索大整数复验可用`npm run tauri -- build --debug --no-bundle --features smoke-test -- --locked --offline`，然后`python3 scripts/measure_saved_integer.py --binary .tools/target/debug/anime-wallpaper --output .tools/runtime/saved-integer-<新批次>`；保留普通Release。工具在桌面／新目录前核对专有标记，仅修改本批种子进程退出后的固定甲／乙规则ID，再以相同固定程序验证操作和两次重启；拒绝其他夹具／路径，SQLite结构及原乙spec字节保持。该工具与合成事件不替代用户数据、实体输入或跨平台验收；相关风险已纳入test:validation。

~~~bash
VITE_ANIMEWALLPAPER_PERFORMANCE=1 npm run tauri -- build --no-bundle --features smoke-test -- --locked --offline
# 已确认可见时，刷新率填实际值，output必须是全新批次：
python3 scripts/measure_performance.py --output .tools/runtime/performance-<新批次> --refresh-hz <实际Hz>

# 有界长程采样：先用60秒复验工具，再用1800秒记录当前场景；不能替代完整M5验收。
python3 scripts/measure_performance.py --scenario stability --duration-seconds 60 --workflow --output .tools/runtime/stability-offline-<新批次> --refresh-hz <实际Hz>
python3 scripts/measure_performance.py --scenario stability-live --duration-seconds 1800 --workflow --output .tools/runtime/stability-live-<新批次> --refresh-hz <实际Hz>
python3 scripts/measure_performance.py --scenario stability-live --duration-seconds 1800 --workflow --preview-goal 300 --output .tools/runtime/stability-coverage-<新批次> --refresh-hz <实际Hz>
# 此场景仅验证真实预览冷热路径，允许hidden，不替代可见网格：
python3 scripts/measure_preview_cache.py --output .tools/runtime/preview-cache-<新批次>
# 固定预览故障经过真实资源协议/IPC/界面，零HTTP请求：
python3 scripts/measure_identity.py --scenario preview-errors --output .tools/runtime/preview-errors-<新批次>
# 验证后恢复普通Release，避免试用运行自动退出／诊断IPC版本：
npm run tauri -- build --no-bundle -- --locked --offline
~~~

各脚本参数、数据范围、前置与结果按[性能](validation/performance-2026-10-11.md)、[真实缓存](validation/preview-cache-live-2026-10-12.md)等报告；已有诊断批次不覆盖。完整Rust／静态检查、CI配置与远端结果是不同证据，见[Git记录](GIT_PROGRESS.md)。

稳定性采样使用本批次固定二进制副本、空XDG目录和自己的窗口。每30秒往返滚动／顶部稳定并保存一段轨迹，最长1800秒；完整分段、可见网格和正常退出才算场景执行成功，不自动冻结性能预算。`stability`为1000条合成元数据／SVG；默认`stability-live`为当前一页最多24张匿名Safe预览；不启用并通过下述覆盖模式时，两者不能当作300张不同真实图片。`--workflow`经现有界面反复查看、添加后移除本地收藏，首段和每5分钟切换最新／总分查询；不读凭据、不发送源站收藏或评分。结束后只读核对专属数据库的完整性、记录计数和空同步队列。

2026-10-16测量预检：`measure_performance.py`在桌面检查／创建输出目录前静态核对新CLI协议，再以同一打开FD执行`--animewallpaper-measurement-preflight-v1`，5秒／stdout与stderr合计8KiB。仅smoke产物在网络、窗口和Storage前返回固定JSON；嵌入JS检查前端桥／DOM／图片就绪能力。旧smoke缺新协议也拒绝，不向未知产物传参数。须按上方双构建开关重建；普通前端smoke会明确提示缺桥。采样源码冻结现在额外包含measurement_preflight.py。此检查不启动GUI、不创建XDG目录，不代替运行／呈现验收。

新稳定性模式要求上述命令级`VITE_ANIMEWALLPAPER_PERFORMANCE=1`，仅该前端产物动态安装只读固定计数的预览队列诊断，卸载撤销。普通Release构建不得携带该变量，Vite会移除诊断入口及模块。队列每秒／动作边界采样，每段最多64个快照，保留取消中但尚未结束的解码数；段末须恢复空闲。Rust段末近似快照另记读取槽、共享读取弱引用／活动／成员、网络等待与活动数；采样不清理状态，旧缺项保持未知。`--instrumentation full`（默认）每帧校验DOM，`light`每秒及段末校验，其余滚动、操作和回调轨迹一致；必须同一固定构建、时长、交互、显示环境分开测量才能比较，light可能遗漏瞬态挂载／错误峰值，不代替完整模式验收。动作最多5000个回调时刻，始终记录可见／完成状态，短动作帧间隔不足保持null。

记录rAF原始轨迹／分段统计、整个进程树CPU／RSS／PSS及首尾窗口／线性趋势、运行数据磁盘占用；缺失资源或不支持的Long Tasks API保持不可测。磁盘统计排除测量日志和二进制副本；50ms轮询包含在交互观测耗时中。rAF、自动DOM事件和有仪器的测试构建分别保留限制，不能替代合成器实际呈现、实体输入、生产竞争或其他平台验收。

后续批次按PID／启动时钟分别记录固定进程角色、RSS／PSS／CPU，不读取命令参数；缺失PSS和旧批次缺少分进程字段保持未知。稳定性回执包含租约、注册资源及压缩缓存计数，属于近似快照。采样前检查smoke回执入口，普通Release缺入口立即拒绝；截断／畸形回执会保留失败计数与已有资源样本。段间时间单独记录，扣除动作后仍含等待和IPC，不能视作纯IPC耗时。

`--preview-goal 300`仅配合`stability-live --workflow`：每段经已有下一页按钮至多翻页一次，按站点／图片ID记录已解码条目去重数量，最多2000条、60次翻页；回执只输出数量。至少12次分页且终态达到300才通过覆盖检查，查询重置产生的重复不重复计数。48是短程工具验证目标，不替代300张验收；ID去重不代表图片内容哈希去重、实体输入或合成器实际呈现。页面不可继续、挑战／错误、预览失败或覆盖不足均保留失败，不自动绕过或重试。

Linux测试构建可用`--cache-model document-browser`或`document-viewer`与同长度、同交互的默认模型作分开运行的对照。默认值只读取原生模型，旧批次没有回执时仍为未知；每段与终态都核验请求／原生实际值，显式对照缺回执或不匹配则不通过。此参数只改变测量进程的WebView上下文，不修改宿主WebKit、共享配置或生产默认行为。可选Rust依赖复用锁定的webkit2gtk 2.0.2（已在原有Tauri依赖闭包及许可清单中）；不安装系统库。模型含义见[枚举](https://webkitgtk.org/reference/webkit2gtk/stable/enum.CacheModel.html)与[设置方法](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebContext.set_cache_model.html)，原生访问以本地锁定Tauri 2.12.2源码`Webview::with_webview`／`PlatformWebview::inner`为依据。短程比较仅定位线索，不能代替长期资源验收或直接证明泄漏根因。

2026-10-12预览保存交付：新增image0.25.10及6个新增包（含image自身），cargo下载仅使用project-env.sh指定的项目.tools/cargo，构建仍在.tools/target。首次沙箱DNS失败后通过网络审批下载，未安装宿主或共享包、未更改系统库／PATH。继续开发保留缓存；清理仍按本节仅处理项目专属目录，用户保存文件单独保留。

测量专用诊断补充（2026-10-13）：`--instrumentation full|light`分别逐帧／每秒扫描布局，滚动与动作回调不变，报告必须回执实际模式。队列每秒、动作边界及段末返回固定计数；Rust逐锁读取槽、共享读取与调度近似计数，不作为瞬态峰值。新增三个预览IPC累计请求计数仅在smoke构建命令入口启用，不代表成功次数；旧报告缺字段保持未知。框架回调数量只取锁定Tauri 2.12.2调试Map的size，不读取或调用回调；不支持时null。普通前端构建不安装诊断桥。

分类旁证工具`scripts/inspect_process_memory.py --pid <本次PID> --binary <本项目.tools/runtime下measured-release> --output <全新JSON>`只读本次进程树固定smaps_rollup数值，核对二进制、PID与启动时刻，排除PID复用；不输出映射地址／路径／参数，不识别具体JS堆、解码器或分配器泄漏。对照时必须注明采样时点，未取得末快照不补造。

真实同网格测量入口（2026-10-13）：显式`VITE_ANIMEWALLPAPER_PERFORMANCE=1`与smoke构建后，`python3 scripts/measure_performance.py --scenario stability-live-grid --duration-seconds 120 --instrumentation light --output <全新专属目录> --refresh-hz <实际显示模式>`。此场景禁止workflow/preview-goal；测试命令仅现有匿名API／Safe／单页24、最多20页／120秒，固定300条，交给当前网格，不放宽生产分页。准备失败显示错误并保存固定类别；回执要求准备身份固定、全部300条有解码完成观察、库无收藏／查看／同步写入。解码／失败观察按ID和代次绑定，清理后不保留App闭包；每秒DOM观察只能作为补充，不能推定所有短暂完成或失败。仍不证明实体输入／实际呈现。短程通过后另做30分钟和千条真实验收。

2026-10-14预览路径／原生诊断：同一显式测量构建支持离线`--preview-mode normal|placeholder|lease-only`，默认normal；无图模式不可替代图片浏览验收。可选`--dom-cohort`仅观察首批256个卸载卡片WeakRef，不强制GC；`--native-frames`每段监听本窗口GDK after-paint并补读最近32帧，最多8192条／120秒，停止后释放；另保留每段末已有历史快照。缺帧／缺呈现时间保持未知，截断不能报通过；段间IPC不在轨迹内，也不证明WebKit正文或实体输入呈现。`--gdk-backend wayland`仅修改测试子进程变量，默认x11兼容基线不变，两种后端结果分列。

离线normal专属测试可加`--web-cache-probe`：滚动结束后等待本轮WebKit上下文内存／磁盘缓存异步清除回调，再继续空闲60秒；15秒超时取消且不报完成，丢弃调用也撤销取消令牌，不删除Cookie／本地存储／业务数据。加`--web-cache-idle-control`则跳过清缓存并明确报告空闲对照，其他参数与固定二进制须匹配。新回执记录完成状态和固定方法，旧批次只有调用被接受，仍保持未确认；完成不等于内存归还，单次下降不证明缓存根因。`JSC_logGC=1`只在需要GC诊断的本次命令前设置；native.log与结构化stdout分开，日志容量／分配估计不当作存活对象或PSS，不强制GC。采样器启动时保存源码副本／摘要，GC缺项和未知不按0处理；本轮记录见[预览路径证据](validation/preview-path-isolation-2026-10-14.json)。所有诊断只存在于smoke／显式测量前端，结束后恢复普通Release。

离线资源URI对照（2026-10-14，smoke＋显式测量前端）：`--resource-uri-mode unique|stable-offline`，默认仍为原独立租约地址。stable-offline仅允许stability／normal／无workflow／无缓存干预；租约申请／释放与队列不变，URI保留资源代次／图片身份、折叠租约序号，Rust仍只读取有当前活动租约的离线SVG／JPEG，远端资源拒绝。每段及终态确认实际图像地址；两种URI组都统一重挂载起点，避免旧地址混入。此策略只在测试配置启用，生产资源权限和地址不变；短验不能当长期改善，须同构建／同冻结采样器／独立空XDG作匹配对照。实际结果追加既有资源证据，不先假定唯一地址是增长原因。

2026-10-14 Linux目录原型复用锁定GTK0.18.2作为直接依赖（原有Tauri依赖闭包），未安装新crate／宿主包；许可证清单已按manifest重生成。目录专项测试：`python3 scripts/measure_downloads.py --directory --output .tools/runtime/<全新目录>`，需要smoke构建与可见解锁桌面，使用GTK合成原生选择／取消响应、真实匿名Sample和本批XDG固定目录；不等于实体输入／Portal验收，正常构建不含合成入口。外部目录许可仅在进程内，saved-previews以外的测试文件仍是本批持久业务数据；不随缓存清理删除。方法与原始批次见[下载报告](validation/download-writer-2026-10-12.md#linux自选目录与重启重新授权2026-10-14)。

2026-10-14下载竞争短程：smoke构建后，`measure_performance.py --scenario live --download-variant preview|sample --refresh-hz <当前实际值> --output <新目录>` 使用同一双任务启动器／100ms活动观察，核对网格身份、实际活动与首尾空闲、受控默认目录文件和SQLite摘要。相同固定构建／采样器／视口及独立空XDG串行对照，测量期间不并行编译或测试；preview首批含后台回归仅作预检，正式pair无该重叠。短任务的重叠覆盖单列，不以两次保存成功替代持续竞争；没有充分新假设／覆盖不长验。原始及限制见[专项](validation/performance-2026-10-11.md#下载双任务短程方法与匹配对照2026-10-14)。

2026-10-14有界原文件新增md-5 0.10.6，与现有digest 0.10复用；仅下载该单包到项目.tools/cargo，Cargo锁其余版本未变，未安装宿主／共享依赖。原声明MIT OR Apache-2.0，本项目采用MIT并保留全文，许可证闭包已按离线metadata更新（339 Rust／86 npm条目）。复验原JPEG可用`sample_probe <全新.tools/runtime目录> original latest`；应用六阶段为`measure_downloads.py --original --recovery-faults --retry --output <全新目录>`。短程竞争增加`--download-variant original`，`--original-file-selection largest|smallest`只改变所选任务工作包；须核对构建／采样器／网格／显示匹配，字节与尺寸不作独立因果。本批网格改变，保留描述结果、不冻结预算。

2026-10-14 PNG接续只复用现有image PNG功能，未新增包／宿主组件。`sample_probe <全新项目runtime目录> original-png 1270411,1270347`以两个已知公开Safe ID复验；应用六阶段用`measure_downloads.py --original --original-format png --recovery-faults --retry --output <全新目录>`，JPEG格式回归改jpeg。PNG竞争`measure_performance.py --scenario live --download-variant original --original-format png --refresh-hz <实查值> --output <全新目录>`；本批首张预览前超时0任务，条件未变不机械重试。MIME、扩展名与文件审计按持久format校验；最后恢复普通Release。

2026-10-15目录持久专项：复用同一隔离构建与GTK，`measure_downloads.py --directory --remember-directory --output <全新项目runtime目录>`。五阶段只在本批XDG／固定目录明确记住、恢复、撤销并重新授权；记录仍为真实Sample与原始SHA。018不新增依赖／宿主安装；普通Release收尾恢复，日常授权与文件不操作。方法／边界见[下载报告](validation/download-writer-2026-10-12.md#linux明确记住目录与0182026-10-15)。

2026-10-15权限失败专项：`measure_downloads.py --directory --directory-permissions --output <全新runtime目录>`，仅独占创建的本批固定目录0555，finally恢复；记录失败与重启／明确重试，日常目录不操作。另可用Rust过滤`actual_directory_permission_failure_preserves_files_and_allows_explicit_new_transaction --lib -- --ignored`在非root Linux专项执行。空间不足／配额／只读挂载未真实制造；不耗尽宿主磁盘或改挂载。

2026-10-15外部图片备份专项：`measure_downloads.py --directory --external-backup --output <全新runtime目录>`。真实Sample用本批原生目录许可，四进程验证备份／源路径暂缺时隔离恢复／撤权拒绝；源文件只临时移去本批原路径，finally不覆盖恢复。512KiB级单文件方法不代表128MiB最大批或性能预算，当前数据／账号不操作。


2026-10-15图片就绪生命周期诊断：显式测量前端与smoke Release后，`measure_performance.py --scenario stability --duration-seconds 60 --instrumentation light --image-ready-mode decode|load --refresh-hz <实查值> --output <全新专属目录>`。先分别短验方法／调用计数／任务释放，通过后同固定副本／冻结采样器600秒匹配对照；仅离线正常网格，禁止与交互、缓存或稳定地址干预组合。load完成不表示完整解码／呈现，生产仍显式decode；组内不并行编译／回归，最终恢复普通Release。无依赖或宿主配置变化。


## 正文合成内容验证（2026-10-16）

仅在需要补正文绘制证据时使用，不作为每轮默认检查。普通前端＋smoke构建后：

~~~bash
python3 scripts/measure_render_validation.py --output .tools/runtime/render-validation-<新批次>
python3 scripts/measure_render_validation.py --live --output .tools/runtime/render-validation-live-<新批次>
~~~

显式--live才匿名访问当前Safe预览／限定Sample，参考可能复读同一活动资源，不读取账号；两模式均新建XDG、只捕获本窗口WebKit可见区域，记录固定二进制／源码SHA。工具复用本机已有Pillow12.3.0（本批实查），没有安装系统／共享依赖；缺Pillow会在启动GUI前失败。工具反例不需要Pillow或GUI，纳入test:validation。结果与局限见[正文合成报告](validation/viewer-2026-10-11.md#webkit正文合成像素2026-10-16)。PNG／正文与专属XDG保留.tools/runtime，不进入仓库资产，不改日常数据或显示设置；完成后恢复普通Release。


## 私有文件系统空间不足验证（2026-10-16）

已有unshare／mount／umount和允许的非特权namespace时，先`npm run rust -- test --locked --offline --manifest-path backend/Cargo.toml --lib --no-run`取得本次测试库路径，再显式运行：

~~~bash
python3 scripts/measure_download_space.py --test-binary <本次输出的测试库绝对路径> --output .tools/runtime/download-space-<新批次>
python3 scripts/measure_download_space.py --pressure inodes --test-binary <同一测试库绝对路径> --output .tools/runtime/download-space-inodes-<新批次>
~~~

脚本先核对专有测试标记和namespace能力，不支持则拒绝；不以普通应用接收测试参数，不安装组件或更改宿主sysctl。固定测试副本、源码、普通文件系统SQLite和合成JPEG留在该批目录，容量256KiB tmpfs只存在于独立user／mount／net namespace。测试结束检查卸载、父namespace及原挂载点身份／空内容；无需清理宿主挂载或修改桌面。方法与边界见[空间不足证据](validation/download-writer-2026-10-12.md#真实块空间与inode耗尽2026-10-16)。


### 锁定公开依赖公告查询（2026-10-16）

`python3 scripts/query_dependency_advisories.py --output .tools/runtime/dependency-advisories-<新批次>`使用已有锁与许可清单绑定，只向官方OSV查询公开注册表包名／版本，需要网络；`--details --output <已有完整批次>`仅补读命中公告，不重新查询版本。脚本保留原始响应及来源摘要，有界／分页／阳性对照失败不会视为无命中。离线风险测试纳入`npm run test:validation`；查询完成不等于依赖修复或安全发行确认。2026-10-27已按官方公告更新三个兼容补丁版并完成普通Release／TLS及隔离下载回归，工具与缓存均复用项目专属目录，无宿主安装或升级。范围、命中分类及接续验收见[公告审视](validation/dependency-advisories-2026-10-16.md)。

2026-10-16明确变体像素验收：复用现有Pillow及smoke构建，`python3 scripts/measure_render_validation.py --variant original --post-id 1270411 --image-format png --output .tools/runtime/<全新批次>`；专用JPEG改`--variant jpeg --post-id 1270411`，原JPEG改original／1262252，Sample回归改sample／1270411。variant隐含显式匿名live读取，post必须是Safe公开ID，image-format仅original允许png；旧产物无专属协议在GUI前拒绝。每批新XDG，本地收藏夹具添加后移除，无账号或源站写回；只捕获本窗口合成PNG，不采集桌面。参考文件JPEG／Original带-source后缀，避免PNG原件与截图同名；采样器及实现源码／锁文件随最终批冻结。当前RGB PNG像素通过；透明／16位PNG仅离线解码，不冒称相应显示验收；普通Release恢复见日志。

2026-10-16启动核验规模：普通前端＋smoke Release后，先执行`python3 scripts/measure_download_recovery_scale.py --count 100 --output .tools/runtime/download-recovery-scale-<新批次>`，方法通过才以同构建／同来源执行`--count 1000 --method <短验report.json> --output <另一专属目录>`。每次由应用初始化独立XDG空库后退出，再只填入本批生成的JPEG和完成记录；下一进程复用生产24条／250ms／单许可。仅smoke增加只读观察脚本／有界回执，不增加生产恢复hook。复用已有Pillow，无安装依赖；预检磁盘余量，不耗尽宿主空间。结束恢复普通Release，实际结果与限制见[启动核验规模](validation/download-writer-2026-10-12.md#生产节奏的百条与千条启动核验2026-10-16深夜)。

2026-10-16来源证明核验复用宿主已有npm12.2.1附带sigstore5.0.0（只读`/usr/lib/node_modules/npm`），无安装／全局改动。官方TUF缓存仅本项目`.tools/runtime/sigstore-tuf-2026-10-16`，精确提交Git树／原文和原失败保留`.tools/runtime/rolldown-provenance-2026-10-16`；日常运行不依赖该工具。验证命令：`node scripts/verify_npm_provenance.mjs docs/licenses/upstream/rolldown-1.2.13-attestations.json package-lock.json /usr/lib/node_modules/npm .tools/runtime/sigstore-tuf-2026-10-16 --offline`。首次在线核验需去掉`--offline`并按网络权限流程执行；离线缓存不全／过期拒绝，不回退联网。其他主机应传实际已有npm目录；不自动安装工具。

2026-10-17持续回环竞争方法：仅smoke构建（无需VITE测量桥）后，`python3 scripts/measure_competition_local.py --output .tools/runtime/competition-local-<新批次> --control --refresh-hz <实际模式>`，同构建另用新目录去掉`--control`运行双下载。固定千条SVG、两张生成JPEG、约14秒／正文、30秒浏览；仅本进程127.0.0.1、生产协调与单后台槽、专属XDG／只读桌面与进程树采样，不访问源站或用户数据。先方法短验；协议／源码／文件及库审计失败不进入长验。b实测匹配组来源保留runtime；结束恢复普通构建并检查测试命令剔除。无宿主工具安装或网络服务配置。

2026-10-17较大原JPEG：`sample_probe <全新项目runtime目录> original 1270585 --large-original-jpeg`为独立16MiB正文调查，沿用20秒请求时限；应用当前JPEG原文件16MiB，其他保存／查看预算分别保留。真实详情与六阶段用`python3 scripts/measure_downloads.py --output <新runtime目录> --original --post-id 1270585 --recovery-faults --retry --detail-save`；该选项只在本批种入公开本地收藏后经实际详情按钮保存，200ms采样进程树，不操作日常记录。持久副本核验工具`measure_large_original_backup.py --output <该批目录>`，a失败且备份已发布时可显式`--resume`，只核验既有备份并保留独立b证据。固定版本源码／二进制／原图只在忽略的runtime保留，无系统变更；继续验证使用新目录／保留现有证据，不批量覆盖。

2026-10-17系统依赖准备：`python3 scripts/collect_system_runtime.py --output <项目内全新JSON> --raw .tools/runtime/<全新目录>`。仅对本项目可信普通二进制复用/usr/bin/ldd、readelf及pacman -Q；不执行安装／网络。拒绝加载器覆盖与既有证据路径，局部环境，命令15秒／输出1MiB返回后检查，库512条／每库512MiB／总4GiB，许可文件每包256份／每份4MiB。返回后输出检查不是硬内存隔离。许可读取限/usr/share/licenses，根外记录未读。当前最终加载器名称别名绑定未过，工具尚不能单凭初始成功标志作为完整验收；原始输出／源码在system-runtime-2026-10-17-b。

2026-10-18图片绘制路径诊断：测量构建可在`--scenario stability --instrumentation light --image-visibility visible|hidden`下比较网格img的CSS可见性；仅离线SVG、正常预览、独立URI及无其他干预，保留加载／decode和布局。每段读取当前图片计算样式／解码／正布局尺寸，缺项拒绝；旧产物在开窗前由`ANIMEWALLPAPER_IMAGE_VISIBILITY_V1`拒绝。先各60秒方法短验，匹配600秒须同固定副本及冻结采样器；隐藏组不是图片浏览验收，生产显示不受影响。范围／判断及停止条件见性能报告对应章节。

2026-10-18容量验收：先`npm run rust -- build --release --locked --offline --manifest-path backend/Cargo.toml --example backup_scale_probe`准备项目内生成器，配合smoke构建，运行`python3 scripts/measure_backup_scale.py --count 2 --refresh-hz <实际Hz> --output .tools/runtime/backup-scale-<全新批次>`；32MiB方法通过后count=8验精确128MiB。只向新建专属XDG写入生成JPEG及副本，检查源／归档／持久恢复SHA与独立inode；注释填充不模拟复杂像素或冷盘。普通产物不含该UI注入，结束后恢复普通Release。

2026-10-18可执行映射观察：`measure_mapping_residency.py --binary <已冻结smoke副本> --duration-seconds 60 --refresh-hz <实际Hz> --output <全新目录>`，复用离线SVG light场景，每10秒仅对本次树中的固定目标WebView有界双扫描smaps；只保存计数，布局变化／字段缺项为未知，快照非原子，不改引擎。历史全树短验超成本；本批目标短验p95约80.73ms但4/6覆盖未过，未做600秒。最多一次35ms内布局变化后的完整重读，全部耗时计入100ms原门槛；不同布局不拼接，具体后续以TODO当前待办为准。

2026-10-18大原JPEG面板：smoke构建配合已有backup_scale_probe，运行`python3 scripts/measure_large_download_ui.py --output .tools/runtime/backup-scale-download-ui-<新批次>`。仅本批生成两张16MiB JPEG及独立合成进度目录，验证UI清理取消／确认与图片SHA保留；产物预检要求两个专属协议，结束恢复普通Release。

### 2026-10-18本机阶段打包

复用现有项目环境，普通Release执行 `npm run tauri -- build --no-bundle -- --locked --offline`；随后 `python3 scripts/package_trial.py --binary .tools/target/release/anime-wallpaper --output .tools/trials/animewallpapers-local-trial-2026-10-18 --date 2026-10-18`。脚本只建新目录，不覆盖已有包；包含二进制、启动器、许可与manifest，ldd仅核对当前本机闭包，不证明跨发行版兼容。启动器进程内XDG指向包内runtime，复用原X11／DMABUF兼容变量，不修改宿主；包位于忽略目录，未提交／上传。旧包、共享环境、日常数据均保留。GUI验证数据在.tools/runtime的独立目录，包与摘要见TRIAL及local-trial-package证据。

### 活动恢复副本的普通包升级（2026-10-19）

仅针对该验收缺口执行：`python3 scripts/measure_trial_selection_upgrade.py --previous <旧普通包目录> --candidate <新普通包目录> --smoke <含恢复选择V4的冻结测试程序> --fixture <项目.tools/runtime中已核验的单Sample快照> --output .tools/runtime/trial-selection-upgrade-<新批次>`。工具只创建新安装目录，复用生产选择／返回UI准备、普通包启动器与本次PID窗口；分别等目标库历史推进和后台图片核验，再检查数据／选择绑定／目录身份与图片独立SHA／inode。不会迁移runtime或读日常数据，不等于实体操作验收。风险检查为`python3 scripts/trial_selection_upgrade_test.py`，纳入test:validation；本批方法与边界见final-local-package-2026-10-19证据。

### 原生窗口关闭／在途下载（2026-10-19）

需带smoke测试构建和解锁KDE桌面，运行`python3 scripts/measure_window_close.py --output .tools/runtime/window-close-<新批次>`。仅新XDG、Rust生成JPEG与127.0.0.1临时服务；先完成一项，再在第二项正文中调用本窗口GTK关闭，要求真实Tauri CloseRequested、mapped及退出码0，第二进程核验暂停／完整文件与偏好。不是实体标题栏、普通构建、正文写盘途中或源站验收。结束须恢复普通Release；工具风险测试为`python3 scripts/window_close_test.py`。来源与原始批次见window-close-2026-10-19证据，不作每轮默认测量。

### 2026-10-22 C包运行库材料追加

沿用已有宿主工具及项目环境，无安装／全局配置变更。新鲜原始采集 `.tools/runtime/system-runtime-2026-10-22-c.json` 已校验直接绑定，143库／96包／85个列明许可文件，列明路径错误0，28包无独立列明许可文件。`package_trial.py --system-runtime` 仅接受专用runtime路径下与同程序、当前采集器严格绑定的完整原始材料；原文字节随C包保存，系统库二进制与许可原文不打包。dlopen、WebKit子进程、GPU运行时对象、完整许可／其他系统兼容仍未覆盖，不将材料绑定当发行验收。详见[最终阶段证据](validation/final-local-package-2026-10-22.json) ordinary_c。用户随后主动暂停，未启动进一步动态对象调查。

### 普通程序运行时对象来源（2026-10-23准备，当前环境未通过）

`scripts/collect_runtime_objects.py --binary <项目.tools内已核验普通程序> --output .tools/runtime/runtime-objects-<全新批次>` 仅在映射／磁盘设备视图一致且桌面解锁时运行：独立XDG、固定普通副本、十次一秒可执行ELF映射，绑定设备／inode／磁盘字节和包声明，不读其他进程参数／环境／内存正文。12项工具风险纳入`test:validation`。不替代静态闭包、许可全文、真实日常使用或跨平台验收。

普通22日C的首批观察因映射设备(0,35)与可见文件设备(0,38)不同而未通过；inode相同不推断等价。自进程普通和审批后对照相同，map_files访问errno1，未绕过；最终采集器先检查自身视图，拒绝时不创建输出或启动GUI。条件未变不重复运行，原始记录与限制追加[22日最终包证据](validation/final-local-package-2026-10-22.json)。旧包与日常数据未改写。


2026-10-27运行库许可材料：新工具`package_system_license_texts.py`仅用现有Python标准库、包数据库与已有采集器，不安装依赖。输出限定项目`.tools/runtime/system-license-texts-*`，以原文字节SHA去重，普通tar成员／固定时间戳，可独立重现；完整原始包元数据只在本地核对，交付只含包名／版本／许可投影和原始摘要、包静态文件列表与同一运行库快照。`package_trial.py --include-system-license-texts`只能与同程序`--system-runtime`一起使用，生成前后核对原件，仍不复制系统库二进制或业务数据。

本次旧26日D快照因4个宿主包版本已变化而拒绝，未改写旧证据。现有普通程序`1bee7a2e…ed289`的新快照／原始包元数据在`.tools/runtime/system-runtime-2026-10-27-license-source.json`及同名前缀`-raw/`；最终schema2材料在`system-license-texts-2026-10-27-d/`和`-e/`，同一277成员归档，两次字节一致；b/c的schema1含完整本机包元数据，仅保留本地历史并加禁用说明，打包器拒绝该协议。仅供继续审视，当前程序不含本轮新代码；未来重建后不得直接复用该快照。无系统安装、更改、运行库映射复验或新的应用阶段包，保留原件；后续清理只处理这些本轮专属目录，日常数据和共享缓存不动。


### GTK隔离构建原型（2026-10-28）

仅为M5-05技术备选；根目录`.tools/runtime/gtk-trackerless-2026-10-28`约249MiB，保留以便续查，不进入应用日常工具链。GTK3.24.52及GLib2.90.1档案与GNOME官方摘要相符；Wayland协议1.49来自Gentoo官方镜像，按冻结Manifest的BLAKE2B／SHA512核对，未声称验证上游PGP或固定Manifest提交。原件、来源、准备脚本及工具摘要在同目录。宿主Meson／Ninja和GLib生成器缺失，使用此目录`build-env`的Python3.14 venv，Meson1.9.1／Ninja1.13.0 wheel以哈希锁离线安装；GLib同版本官方源码生成器经`native-tools.ini`注入，不覆盖宿主pkg-config或/usr/bin。

本批先以相同工具配置Wayland协议，仅使用生成的`build-protocols/meson-uninstalled` pkg-config文件指向原XML，未执行install。以下命令复用已核验来源和已配置目录；新建批次应先核验同目录`download.json`／`tools.json`／`glib-tools.json`／`wayland-protocols-1.49.json`并准备相应工具，不能照搬未知下载：

```sh
export PATH="$PWD/.tools/runtime/gtk-trackerless-2026-10-28/build-env/bin:$PATH"
export PKG_CONFIG_PATH="$PWD/.tools/runtime/gtk-trackerless-2026-10-28/build-protocols/meson-uninstalled"
meson setup .tools/runtime/gtk-trackerless-2026-10-28/build-dual .tools/runtime/gtk-trackerless-2026-10-28/source/gtk-3.24.52 --prefix "$PWD/.tools/runtime/gtk-trackerless-2026-10-28/prefix-dual" --native-file .tools/runtime/gtk-trackerless-2026-10-28/native-tools.ini --libdir lib --buildtype release --wrap-mode nodownload -Dtracker3=false -Dwayland_backend=true -Dx11_backend=true -Dgtk_doc=false -Dman=false -Dintrospection=false -Ddemos=false -Dexamples=false -Dtests=false -Dinstalled_tests=false
ninja -C .tools/runtime/gtk-trackerless-2026-10-28/build-dual -j4 gdk/libgdk-3.so.0.2420.32 gtk/libgtk-3.so.0.2420.32
```

以上变量只应在任务子shell使用。实际已配置目录可直接执行ninja，不需wipe／重新下载。未执行`meson install`、ldconfig、系统包安装或全局配置修改，prefix目录并未组装。测试只对子进程设置`LD_LIBRARY_PATH=<root>/build-dual/gtk:<root>/build-dual/gdk`，并以`LD_DEBUG=libs LD_DEBUG_OUTPUT=<root>/loader-<批次>`绑定加载器记录；普通采集器继续拒绝覆盖，不将此原型冒充标准系统快照。ldd -r的返回码0也可能附未解析符号，必须检查正文；X11-only对照即有5处。

现有冻结smoke `download-list-states-2026-10-28-integer-green/anime-wallpaper-smoke`先经原`measure_identity.py`检查X11；Wayland用同根目录的冻结副本，只将GDK_BACKEND改为wayland，并将副本的仓库根定位固定回本项目，原路径／产物／数据限制不变。首次副本根定位错误在创建输出前拒绝，原文件／日志保留。新数据分别在`download-list-states-2026-10-28-gtk-trackerless`及`...-gtk-wayland`，各77项、完整性／外键和五表零写入通过；这不是实体输入、全部Wayland／日常、真实账号或最终包验收。

需要清理时先确认没有进程仍使用此原型，再仅移除上述本次专属目录中的build-env、build/build-x11/build-dual/build-protocols或其全部根目录；须先按证据需要保存report、来源、摘要、源码档案、脚本和日志。两个测试输出的程序／数据亦须按其报告核对后单独处理。无需卸载宿主组件或恢复全局变量，日常库、E／D、普通Release与共享缓存不得清理。当前完整原始材料保留，详情见[同一许可范围证据](validation/native-license-scope-2026-10-28.json)。


同一原型补验原生目录选择器：冻结`measure_favorite_export_directory-wayland.py`只将原工具的GDK_BACKEND由x11改为wayland，保留所有路径／数据限制，经PYTHONPATH指向原scripts复用启动器。输出`favorite-export-directory-2026-10-28-gtk-wayland`及`...-modules`各三阶段通过；后者唯一增加本进程`GTK_PATH=/usr/lib/gtk-3.0`，两个已有KDE模块实际初始化，6条加载提示消失。此环境没有进入产品启动器；不以合成原生响应代替实体输入、IME或Portal验收。原型运行库数据／locale仍未安装，GTK_PATH不能解决所有编译前缀／重定位问题。两个模块的发行包字节、官方源档案和源码头不同许可表达式另存kde-module-license-report.json；该包在前次静态闭包外，是新增动态审视范围，未作为系统原文28项已解决。当前目录约250MiB，保留上述原件和检查证据，无共享环境恢复项。

## 1.0.2 构建环境补充（2026-10-31）

沿用项目专用 Node／Rust 与 Ubuntu 22.04 镜像。新增 `libsecret-tools 0.20.5-2` 仅安装在派生构建镜像 `localhost/animewallpapers-builder:jammy-gtk3-secret`，对应镜像 ID `ef733e23ce689685c2b039cef0661cc5e7f446cc0515a1340dd706dd4bbb7a11`；原镜像与全局宿主软件保持不变。后续 AppImage 计划随包提供助手，安全存储由宿主已有 Secret Service 承担。

构建副本与缓存仍在 `.tools/appimage-build/work/`，旧 1.0.1 证据保留在该副本的 `.tools/release-evidence-1.0.1/`，本版使用独立 `.tools/release-evidence/`；源包缓存保留供后续核对复用。CLI 受宿主文件监视资源不足影响时使用 [已验证 AppDir 路径](../scripts/appimage/README.md#文件监视资源不足时)，不调整 sysctl。临时 Vite 验证服务仅监听回环并已在验证后关闭；本版没有安装全局工具、修改 shell 配置或系统库。所有工具、容器与构建目录保留供继续维护，清理仅限本项目已创建的专属目录和镜像，不能运行全局 prune。

## 2026-10-31：本机 KDE 应用图标关联修复

用户指出标题栏旧图标。诊断期间仅修改 `/home/user/.local/share/applications/animewallpapers.desktop` 的 `Icon` 字段，从 `/home/user/disks/library/appimage/.icons/animewallpapers` 改为项目 `backend/icons/icon.png` 的绝对路径，备份原文件并执行 `kbuildsycoca6 --noincremental`。`Exec`、`TryExec`、`StartupWMClass` 未修改；未安装宿主依赖或修改桌面服务配置。已打开窗口仍缓存旧图。

用户随后确认清理旧安装入口；该桌面文件与项目 `backend/icons/icon.png` 已不在原路径，保留这些删除，不自动重建入口或恢复图标。当前 Linux 配置与程序实际引用的 `128x128.png` 等图标仍在，重新打开同一普通试用版后原生标题栏确认使用 tile。

诊断时的桌面入口原文、替换稿与摘要位于 `.tools/runtime/kde-titlebar-icon-2026-10-31/`；它们是历史副本，不作为恢复用户已删除入口的自动步骤。将来如明确要求恢复旧安装入口，先重新核对用户当前安装位置与图标路径，不能直接复制旧副本。实际原生标题栏截图核验见 [证据](validation/linux-kde-titlebar-icon-2026-10-31.json)。

## 1.0.2 正式交付构建（2026-10-31）

复用项目专用 rootless Podman 环境、Ubuntu 22.04 builder `ef733e23ce68`（含 libsecret-tools 0.20.5-2）和测试镜像；源码、工具、依赖缓存及 target 均在 `.tools/appimage-build/work`。编译／测试／来源审计均无网络，未安装宿主包或修改 sysctl。既有源码缓存足够覆盖 86 个精确 Ubuntu 源包；最终 169 ELF 含新增钱包助手。

保留 `.tools/appimage-build/work/.tools/release-evidence` 的最终 AppDir、原始日志、许可／源码材料、解包及探测证据；`releases/1.0.2` 是正式交付，不作为临时目录清理。构建／探测容器均 --rm，未留下新服务。旧缓存和旧包保留；没有为继续开发修改共享工具或宿主桌面配置。初次封装 xz 不受工具支持，正式封装采用其支持的 zstd，不更换工具或系统组件。

## 2026-11-03 统一Electron独立交付环境

本轮复用项目专用Node／Rust／node_modules和锁定Electron43.8.6官方档案，无安装或替换宿主工具。debug与普通Release由`scripts/build_desktop.py`分别构建并生成一致性清单，默认特性worker不复用all-features测试残留。独立目录由`scripts/package_desktop.py`离线组装，复用原Electron档案核验、许可材料绑定和第三方源码工具；不复制宿主动态库，不作为Ubuntu构建基线。实际命令见[开发指南](DEVELOPMENT.md#electron网页迁移入口)，身份与验证见[交付记录](validation/desktop-delivery-2026-11-03.json)。

当前锁的rolldown签名核验复用只读`/usr/lib/node_modules/npm`（npm12.2.1／sigstore5.0.0），未安装全局工具。旧Sigstore缓存离线不足时明确失败，随后通过网络审批在项目专属`.tools/runtime/sigstore-tuf-desktop-delivery-2026-11-03/`刷新官方元数据并成功验签。新回执独立归档，旧回执保留；缓存只含公开签名元数据，可在不再需要离线复验时清理这个精确目录，不清旧缓存。

候选目录`.tools/desktop-packages/animewallpapers-electron-2026-11-03/`保留供后续试用，无桌面安装或自动数据迁移；随包启动在XDG用户数据目录创建独立`io.github.ChasYuan.animewallpaper.electron-trial`身份，不写源码／包目录。工作区`.tools/electron-d1/`与正式数据保留。清理构建／候选目录不清用户数据，业务数据须按恢复指南单独备份；不修改shell、系统PATH、共享npm／Python环境或宿主Electron。

2026-11-10发行1.0.11时，应用版本升级改变package-lock摘要，旧rolldown来源回执绑定失败。项目旧TUF缓存离线验证拒绝联网回退；经网络审批在项目 `.tools/runtime/sigstore-tuf-1.0.11-2026-11-10/` 刷新官方公开元数据，复用 `.tools/npm-12.2.0/package` 成功验证来源与发布签名。新回执独立归档，旧回执保留。缓存可在不再需要离线复验时删除该精确目录。
