# 开发环境、工具链与数据目录

整理基准：2026-10-12。当前优先本机原生试用，跨发行版AppImage／GNOME／Mac后移。此文件给出继续开发的环境与恢复边界，不重复逐轮验证；原始安装／版本经过见[历史快照](history/README.md)，验证见[索引](validation/README.md)。

2026-10-14导航优化：版本表与桌面表各保留实际采集日期，本次没有重新采集或安装。已有环境的日常迭代直接用[README检查选择表](../README.md#按改动运行检查)；缺工具或环境变化才读安装段，GUI／性能交付才读测量段，清理／停用才读归属恢复段。以下候选场景和诊断参数不构成每轮必跑清单，当前任务从[TODO第2节](../TODO.md#2-下一轮起点)选择。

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

优先复用已有兼容环境。以下是新环境准备命令，不要求每轮执行，也不授予系统安装权限：

~~~bash
npm_config_cache="$PWD/.tools/npm-cache" npm ci --ignore-scripts --no-audit --no-fund
bash scripts/setup-rust.sh
npm run rust -- fetch --locked --manifest-path src-tauri/Cargo.toml
~~~

安装器脚本仅适用Linux x86_64或Darwin arm64；下载固定版本并SHA校验，写项目.tools、no-modify-path，Mac安装分支未实机验证。缺GTK／WebKit等原生库时先复用兼容宿主或隔离构建环境，不为本项目擅自更换系统库。

日常命令与按改动检查见[README](../README.md)；Rust／Tauri由scripts/project-env.sh设置项目CARGO_HOME／RUSTUP_HOME／TARGET和子进程PATH，不改共享rustup默认、shell或系统配置。Node依赖／CLI在node_modules，禁止全局安装开发依赖。

2026-10-16安全依赖接续：仅下载rustls0.23.46到`.tools/cargo`并更新锁，GTK3继续使用既有0.18绑定；glib原发布包按SHA核对后在`src-tauri/vendor/glib`保留121个原文件，仅回移上游两行out-pointer修复。来源、原文件摘要与MIT原文见[补丁说明](../src-tauri/vendor/README.md)，无宿主／共享依赖或桌面运行库变更。`python3 scripts/verify_vendor.py`为可复现完整性核对；其`--archive`参数可额外绑定原始`.crate`。离线许可／OSV工具校验该副本，仍查询原glib版本并明确保留本地补丁字段；不能由path来源而跳过漏洞查询。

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

以下为场景入口，不是每轮必跑清单。环境未变化时复用已记录工具链；性能测量需记录本批实际显示模式与运行环境，可见验证仍需当批桌面前置检查。日常检查选择见 [README](../README.md#按改动运行检查)。

测量前写清假设、单变量、匹配对照、判断与停止条件，检查脚本当前参数和已有报告；先短验方法与覆盖，必要时再长验。相同构建／采样器／列表／视口／后端与独立数据目录用于可比较对照，不混用不同批次推因果。2026-10-14异步缓存清除完成及unique／stable-offline对照已完成且未证实改善，后文保留复现方法，不作为默认接续动作。记录原始数据和代码／采样器来源，业务终态、资源释放、输入和呈现分别验收。

~~~bash
npm run env:baseline
python3 scripts/collect_environment.py --display
python3 scripts/check_desktop.py
~~~

环境采集只读、不安装、不改显示；显示采集在KDE用kscreen-doctor，Mac分支待实机。前置退出0=确认未锁屏（仍需窗口实际可见），2=锁屏，3=未知；沙箱权限不足按工具审批，不修改安全设置。

本机默认图形路径曾报GBM缓冲错误。已用进程级WEBKIT_DISABLE_DMABUF_RENDERER=1，试用另用GDK_BACKEND=x11；这是兼容路径，不证明GPU加速或性能通过。依据沿用[Tauri图形说明](https://v2.tauri.app/develop/debug/linux-graphics/)，本次未新查运行时。

测试构建和正常产物必须区分：

当前两种构建共用 `.tools/target/release/anime-wallpaper`，恢复普通产物只在测试构建覆盖该路径后需要；未启用测试特性的普通离线迭代无需例行构建／恢复。后续如分离测试 target 与启动路径，应同时调整测量脚本和试用入口；本轮未改动这些路径。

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

已有unshare／mount／umount和允许的非特权namespace时，先`npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --lib --no-run`取得本次测试库路径，再显式运行：

~~~bash
python3 scripts/measure_download_space.py --test-binary <本次输出的测试库绝对路径> --output .tools/runtime/download-space-<新批次>
python3 scripts/measure_download_space.py --pressure inodes --test-binary <同一测试库绝对路径> --output .tools/runtime/download-space-inodes-<新批次>
~~~

脚本先核对专有测试标记和namespace能力，不支持则拒绝；不以普通应用接收测试参数，不安装组件或更改宿主sysctl。固定测试副本、源码、普通文件系统SQLite和合成JPEG留在该批目录，容量256KiB tmpfs只存在于独立user／mount／net namespace。测试结束检查卸载、父namespace及原挂载点身份／空内容；无需清理宿主挂载或修改桌面。方法与边界见[空间不足证据](validation/download-writer-2026-10-12.md#真实块空间与inode耗尽2026-10-16)。


### 锁定公开依赖公告查询（2026-10-16）

`python3 scripts/query_dependency_advisories.py --output .tools/runtime/dependency-advisories-<新批次>`使用已有锁与许可清单绑定，只向官方OSV查询公开注册表包名／版本，需要网络；`--details --output <已有完整批次>`仅补读命中公告，不重新查询版本。脚本保留原始响应及来源摘要，有界／分页／阳性对照失败不会视为无命中。离线风险测试纳入`npm run test:validation`，当前7组41项；本批仅完成审视，未修复依赖，不可作为安全发行确认。范围、命中分类及接续验收见[公告审视](validation/dependency-advisories-2026-10-16.md)。

2026-10-16明确变体像素验收：复用现有Pillow及smoke构建，`python3 scripts/measure_render_validation.py --variant original --post-id 1270411 --image-format png --output .tools/runtime/<全新批次>`；专用JPEG改`--variant jpeg --post-id 1270411`，原JPEG改original／1262252，Sample回归改sample／1270411。variant隐含显式匿名live读取，post必须是Safe公开ID，image-format仅original允许png；旧产物无专属协议在GUI前拒绝。每批新XDG，本地收藏夹具添加后移除，无账号或源站写回；只捕获本窗口合成PNG，不采集桌面。参考文件JPEG／Original带-source后缀，避免PNG原件与截图同名；采样器及实现源码／锁文件随最终批冻结。当前RGB PNG像素通过；透明／16位PNG仅离线解码，不冒称相应显示验收；普通Release恢复见日志。
