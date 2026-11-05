# 开发与维护指南

当前源码使用统一Electron＋原Svelte＋Rust业务核心：Y固定API；K列表／详情／补全使用用户授权的同Session隔离流式API，账号读取与普通写回已接API，普通宿主只保留验证／固定会话清理，拒绝业务HTML；旧非API入口与Tauri外壳已退役。当前程序／证据见[STATUS](../STATUS.md)，剩余工作见[TODO](../TODO.md)，职责与兼容退出条件见[架构](ARCHITECTURE.md#当前迁移实现与兼容退出条件)。本页只保存可复用的运行、检查及维护方法。

应用介绍与正式版启动见 [README](../README.md)。本页保存开发、验证与文档维护约定。

## 文档更新与事实归属

只更新本次变化的事实，不要求每轮同步全部文档或新建报告。README保留介绍与导航，STATUS只留当前程序和证据边界，TODO只留未完成动作；已完成细节进入既有日志／验证记录。历史章节标明日期与适用程序，不能继续称“当前”。

同一事实只在下表所属位置展开，其他入口用链接；不要在README、AGENTS和开发指南重复追加候选哈希、测试数字或逐轮进展。修改共享文档前检查已有差异，整理仅以当前工作区为基础，保留原有未提交成果。

| 事实 | 维护位置 |
| --- | --- |
| 当前选用程序与交付边界 | STATUS；启动操作在TRIAL，完整身份在发行manifest或对应候选验证记录，不互相冒用 |
| 当前任务、优先级、完成条件与未验限制 | TODO；完成或用户接受后移出当前任务，结果与证据范围简记开发日志 |
| 范围决定、接口契约、架构或使用方法 | 各领域原文；按需更新，不复制到多个入口 |
| 常规检查 | 开发日志简记实际结果与限制 |
| 新契约、复杂故障／恢复、实机验证 | 领域证据；有新增证据时运行 `python3 scripts/build_validation_index.py` |
| 可重复执行的开发规则 | 仓库 AGENTS |
| 版本方向与依赖顺序 | ROADMAP；不复制当前待办或声称能力已开放 |
| 现有K会话／停止条件与未来统一设计 | KONACHAN_SESSION_PLAN保存浏览器授权与同Session API方案；ARCHITECTURE保存双站目标和边界；DEVELOPMENT_REVIEW保存本轮发现，任务仍只在TODO |

旧记录保留当时事实，不作为当前任务或强制流程。`scripts/check_doc_preservation.py` 仅核对 2026-10-28 的固定历史快照，不是后续通用门禁。日常只检查改动文档的链接、事实与差异；纯文档不强制全仓快照。未提交的可运行交付／重要恢复检查点使用 `scripts/snapshot_worktree.py` 保存源码身份。

## 敏捷切片与完成约定

按[TODO](../TODO.md#当前待办)选择一个能观察结果的用户功能切片，每次只补足其必需的接口、状态和恢复路径。最小记录包含：目标行为、已有复用入口、站点差异、失败／取消处理、验收证据与未验项；普通小修不另建方案文档或阶段报告。

双站同类功能沿同一调用链实现；公共逻辑先复用，重复已出现时随切片抽取，域名／API字段／分页／评分差异留在适配层。迁移所需的运行时解耦属于当前工作，但不因此重写业务框架或全仓改目录。每个临时旧入口记录替代路径和退出条件，新路径验收后及时删除专属实现，不无限维护双轨。

功能覆盖沿用[双站功能矩阵](DEVELOPMENT_REVIEW.md#双站功能基线与迁移缺口)，以原Tauri yande.re实际用户动作为核对单位：旧入口、新入口、失败恢复及验证证据均须有去向。既有矩阵只维护范围，具体缺项与完成条件归TODO，实际交付归STATUS；不再增加平行迁移台账。若API尚无等价契约，记录差异与阻碍，不能静默删功能或恢复HTML／DOM兜底。

切片与最终交付按四项质量门槛核对，复用现有测试和证据，不为此新建流程表：

- **功能覆盖：** 对应用户动作能在普通程序走通；迁移核对包含导入导出、系统打开、默认主页和快照恢复等非浏览入口，双站差异有契约依据。
- **故障恢复：** 随改动覆盖取消／迟到、跨站／账号隔离、未知写入、下载不覆盖及数据迁移／恢复；不为无关风险扩大专项。
- **证据分层：** 代码接入、离线通过、目标站真实契约、普通GUI分别记录；受阻保留“待验”并推进独立工作，不用额外模拟数量替代实测。桌面条件具备后尽早验证新运行时已有路径，不全部推迟到最终打包。
- **交付验证：** 按下方检查选择表执行，共享接口等变更做完整离线回归；最终普通Release核验当前KDE双站日常路径、登录重启、升级／回退及短时资源表现，不默认增加其他平台或长期压力门槛。

只在可集中试用、运行时／构建边界变化或正式交付节点出包，不为每次小改动重复全量回归和打包；通过且未受影响的证据可复用。

迁移涉及API传输、通信和会话存储：旧API／WebKit／网页会话的成功证据只能作为对应范围的对照；新路径的身份隔离、未知写入、资源／文件权限和数据恢复随切片验证。避免额外流程表、进度百分比、工期与无关专项，复杂决定留在对应领域原文。

## 本机开发与试用

先按[环境基准](DEVELOPMENT_BASELINE.md#安装与日常运行)将项目已有 `.tools/pinned-node-bin` 加入当前命令PATH，复用本地依赖与Rust工具链，不重复安装。日常使用冻结候选见[TRIAL](TRIAL.md#kapi读取候选2026-11-04)；开发验证默认用debug：

```bash
npm run check
npm run build:desktop:debug
DESKTOP_WORKER_BINARY="$PWD/.tools/target/debug/desktop-worker" npm run test:desktop
bash scripts/run-electron-trial.sh --debug
```

`test:desktop`不设置worker变量时仅跑协议／角色／桥接模拟；指定上述真实worker才覆盖双向管道、取消／迟到、站点隔离、存储和进程回收。真实worker管道仍是离线检查，不代表源站、原生呈现或账号通过。检查范围见下表；需要完整离线回归时复用同一变量运行 `npm run check:offline`。

### Electron网页迁移入口

标题保留以兼容旧链接。当前Y已迁移API，网页实现只描述K过渡路径。模块地图、受限传输、安全与删除条件统一见[架构](ARCHITECTURE.md)，不在本页逐轮累加功能接线报告。此前命令、协议数值及D1–D6经过保留在[整理前开发指南](history/2026-11-04-review/docs__DEVELOPMENT.md.before-review.md.txt)。

| 入口／产物 | 用途与边界 |
| --- | --- |
| `npm run build:desktop:debug` | `.tools/electron-debug-ui/`＋debug worker；日常管道与源码集成 |
| `npm run build:desktop` | `.tools/electron-ui/`＋普通Release worker；仅在集中试用、构建配置或优化产物验证、正式交付需要时执行 |
| `bash scripts/run-electron-trial.sh [--debug]` | 源码启动器依赖已有 `/usr/lib/electron43/electron`；不会安装运行时。`--encrypted-runtime`可选已有锁定加密副本，两种profile均可组合 |
| 独立随包候选 | 自带Electron，不依赖全局Electron／Node；仍依赖`native-requirements.txt`所列系统库，Y记住登录另需可用Secret Service和`secret-tool` |

两个构建入口成功后分别发布 `.tools/desktop-build-<profile>.json`，绑定宿主、前端源文件／产物、Rust源码／锁／vendor及worker。构建与启动共同核对真实worker版本、完整摘要和精确字节数；单独运行Vite／Cargo不会更新清单。worker被其他特性构建覆盖时应重建匹配布局，不能跳过一致性校验或关闭沙箱。

需要新普通候选时，使用未占用的输出目录；打包工具不覆盖目标、不安装工具、不自动迁移数据，复用已有锁定运行时：

```bash
npm run build:desktop
python3 scripts/package_desktop.py --output .tools/desktop-packages/animewallpapers-next-trial
cd .tools/desktop-packages/animewallpapers-next-trial
sha256sum -c SHA256SUMS
./animewallpapers
```

### 数据隔离与恢复

- 源码入口业务库与锁在 `.tools/electron-d1/data/`，Electron配置在 `.tools/electron-d1/profile/`；debug／Release源码入口共用此试用根，运行前关闭其他入口。
- 随包候选使用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，不导入正式或旧试用数据；回退步骤与具体候选兼容范围以TRIAL为准。
- 业务快照不含浏览器profile、Cookie或钱包凭据；恢复副本重新核对身份，旧未决队列只读核验，不自动重放。双站浏览器Session均仅内存，钱包重认证的反馈范围以STATUS为准。
- 清缓存不清业务数据；仅在相关进程退出且确认不再需要后清理本项目专用临时目录，不删除共享Cargo缓存、既有候选或用户数据。环境准备与恢复见[环境基准](DEVELOPMENT_BASELINE.md)。

### 旧包回退与会话诊断

旧正式包和冻结候选独立保留，只用各自已有启动器／数据目录回退。当前源码不再提供Tauri构建、smoke-test或HTML／DOM业务入口；旧命令属于对应日期的历史记录，不作为当前构建方式。

K定向Session等待诊断可对当前命令设置`ANIMEWALLPAPER_DESKTOP_TIMINGS=1`；默认关闭，仅分类计时，不记录URL、账号、查询、Cookie或正文。桌面不可访问时记录停止点，不关闭沙箱或扩展自动化管道。用户已将故障恢复专项后移至正式使用反馈；保留日常数据保护与离线检查。

## 按改动运行检查

本地迭代先检查受影响范围；同一主交付的连续修改合并收尾，只在新增改动、失败或疑点时重跑。共享接口、迁移、依赖、跨模块集成或正式发布前运行完整离线回归；小步试用按影响范围检查。

当前以补齐既定全功能为优先。切片用于控制范围和失败恢复，可连续实现多个相关切片后合并检查；不以每个切片出普通Release或暂停交付为默认步骤。普通Release仅用于明确试用／阶段交付、优化构建特有行为或性能验证、构建／打包配置变化及发行验收，执行前说明触发原因；完整离线回归和源码检查点本身不触发Release。人工验证条件不具备时，保留缺项并继续独立开发。

| 改动／场景 | 本地检查与扩大条件 |
| --- | --- |
| 纯文档 | 差异、事实、链接；不跑应用测试／构建，不扫描未变化的全仓库文档 |
| Svelte／TypeScript | `npm run check`＋受影响测试组；共享查询／DTO、持久化或 IPC 变化同时检查 Rust 与调用方；交互变化验证相关原生 GUI 流程 |
| Rust 业务逻辑 | 修改时跑相关单元／集成测试；收尾保留 fmt 与严格 Clippy；跨模块、依赖或影响不明时跑完整 Rust 离线组 |
| Konachan窗口／Session安全策略 | 旧独立原生宿主、DOM脚本及其专属探针／测试组已退役；共用browser_role仍由`test:desktop`的Session／窗口／Frame API／JPEG组验证，不再运行旧原生宿主诊断 |
| Electron桌面桥接／Session API／共用网页宿主 | 迁移时扩展现有宿主与DTO契约组，覆盖双站隔离、发送者／frame／来源拒绝、进程退出、取消与资源流背压；协议／运行时变化做完整离线回归及受影响普通GUI。已退役的原宿主证据不当作新外壳已验收 |
| 持久会话变更 | 离线覆盖恢复／撤权／清理失败状态；当前Linux运行时实际验证关闭重开、显式退出后重开、钱包不可用、离线、异常退出与K验证入口。不能把profile目录存在或Cookie存在当作账号恢复成功，不将凭据收进夹具 |
| 数据库／账号／取消／写入恢复 | 覆盖旧库升级、数据保留、身份隔离、迟到／超时／中断等受影响风险；生产链路仍需真实场景验收 |
| 验证／测量脚本 | 改动脚本语法与相关 `test:performance`／`test:validation`；这两组是工具测试，不等于应用性能或 GUI 验收 |
| 构建配置／依赖／CSP／资源／权限 | 静态检查、完整受影响语言测试及受影响运行路径；按变更验证所需构建，涉及正式构建／打包配置或需验证优化产物时才构建普通Release |
| 源站契约／GUI／性能 | 新能力、相关实现变化、疑似部署变化或未满足验收时定向复验；条件未变化不反复探测 |
| 跨模块集成／正式候选 | 跨模块集成做完整前端与Rust离线回归，管道测试优先debug worker；写回覆盖默认和实际启用的特性配置。明确交付本机试用候选时构建普通Release。纯文档阶段仍按首行，不触发应用回归 |

测试组只在 [package.json](../package.json) 维护；完整前端／工具检查用统一入口，CI 也调用它。

CI对默认配置worker显式运行真实管道，最后构建统一Electron Release及清单；旧Tauri构建步骤及WebKit／GTK原生依赖已退出。CI现仅运行当前维护目标`ubuntu-24.04`；旧macOS作业已移除，不表示macOS验收通过。AppImage的Linux Bash／ELF检查保持运行，没有跳过Linux测试。Python图片夹具依赖由[`scripts/requirements-ci.txt`](../scripts/requirements-ci.txt)固定到Pillow13.0.0，先创建`.tools/ci-python`虚拟环境，以`--require-virtualenv --only-binary=:all:`安装wheel，并把pip缓存限制到`.tools/pip-cache`；GitHub后续步骤通过`GITHUB_PATH`使用该venv。原生库与`python3-venv`的`apt`安装只存在于GitHub临时Linux runner步骤，不在本机执行。已读取的失败与本地复验见[CI修复记录](validation/ci-environment-2026-11-03.json)。

本机需要复现干净Python依赖时，在项目根执行下列命令；不激活共享环境或修改shell配置。已有完整且兼容的项目环境可继续复用，不必每轮安装。

~~~bash
python3 -m venv .tools/ci-python
.tools/ci-python/bin/python -m pip install --require-virtualenv --only-binary=:all: --disable-pip-version-check --cache-dir .tools/pip-cache --index-url https://pypi.org/simple -r scripts/requirements-ci.txt
PATH="$PWD/.tools/ci-python/bin:$PWD/.tools/pinned-node-bin:$PATH" PYTHONNOUSERSITE=1 PIP_CACHE_DIR="$PWD/.tools/pip-cache" npm run check:offline
~~~


日常Electron管道验证可单独构建debug worker，避免调用包含普通Release的`npm run build:desktop`。需要检查前端产物时另行执行Vite构建；下面的worker测试不证明前端产物、优化构建或普通GUI已通过。

~~~bash
npm run rust -- build --locked --offline --manifest-path backend/Cargo.toml --bin desktop-worker
DESKTOP_WORKER_BINARY="$PWD/.tools/target/debug/desktop-worker" npm run test:desktop
~~~

K受控写回另用实际`account-write` worker运行`scripts/konachan-vote-worker.test.cjs`，通过`KONACHAN_VOTE_WORKER_BINARY`显式指定二进制；缺少二进制直接失败，不静默跳过。此测试以合成API响应贯穿Rust队列、Session API与隔离世界，覆盖默认0↔3、新模式0→1→2→0和越界拒绝，不访问源站。CI在受控构建后执行，再重建默认worker运行普通桌面管道；仅Rust单元测试不能覆盖带`not(test)`的生产特性分支。

默认worker的K普通写回由宿主和Rust共同使用`ANIMEWALLPAPER_K_API_WRITE`选择；普通GUI单图验收后源码启动器默认设为1，`--konachan-read-only`设为0，旧`--konachan-api-write`保留兼容。独立宿主／worker未传开关仍关闭，受控构建继续使用原TRIAL开关和单图范围。`scripts/konachan-product-vote.test.cjs`以`DESKTOP_WORKER_BINARY`指定默认worker，覆盖关闭拒绝、审阅不写入、0→1→2→3→0、丢失回执后只读核验及退出清理失败后的撤权；全部响应本地合成。设置实际worker时由现有`test:desktop`组纳入，单独运行缺worker直接失败。普通GUI指定单图0→3→0已获确认，故障交互边界及后续真实测试的具体授权仍单列。

~~~bash
npm run check:offline -- --list # 只列计划
npm run check:offline           # 类型检查＋全部前端／工具组
npm run check:offline -- frontend
npm run check:offline -- tools
~~~

此入口不含 Rust、构建、真实源站或 GUI 验收。需要完整回归时同时运行 Rust 检查：

~~~bash
npm run rust -- fmt --check --manifest-path backend/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path backend/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path backend/Cargo.toml
# 写回集成／候选还需覆盖受控与诊断特性；仍是离线测试，不授权真实发送
npm run rust -- test --locked --offline --manifest-path backend/Cargo.toml --all-features
# 账号集合定向检查
npm run rust -- test --locked --offline --manifest-path backend/Cargo.toml --test account_collections
~~~

前端与 Rust 检查可并行；共享 Cargo target 的命令顺序执行。桌面管道测试正在使用的worker应固定为已核对的默认配置副本；Cargo全特性测试可能重建target下的同名worker，不能让其覆盖正在验证的普通配置。旧Tauri／smoke-test构建已退役，受控account-write构建不得交作普通试用。

### 关键节点构建与打包验证

普通 Release、阶段包归档与安装／升级验证按需触发，不在每轮修改或主交付结束时自动执行。

| 节点 | 最小必要验证 |
| --- | --- |
| 日常功能／界面小步、文档、测试脚本 | 类型／静态检查与相关测试；交互变化按需定向 GUI 验证，不默认构建或打包 |
| 一批功能可集中试用且用户可参与 | 合并后准备一个普通 Release 及必要阶段包，验证变化的端到端路径 |
| 原生依赖、构建配置、权限／资源加载变化 | 构建普通 Release 并验证受影响启动／运行路径，不默认整套归档 |
| 启动器、包材料、安装路径、升级／恢复链路变化 | 相关打包工具回归；只补受影响的包核验或隔离升级／恢复 |
| 正式候选版／发行前 | 冻结候选、完整离线回归、普通 Release 与产物核验、当前支持范围的启动／升级／恢复与真实日常验收 |

本机 `.tools/ordinary/<阶段>/` 的可执行文件统一命名 `anime-wallpaper`，`binary.sha256` 须校验同一文件。`package_trial.py` 导出归档中的 `animewallpapers` 是另一种布局，不能直接作为 ordinary 激活目录。试用入口须验证备份、激活、实际启动与回退链路，不能只验证二进制单独启动。

一次试用交付提供一个普通程序／必要归档、一个启动入口、可用范围和限制、数据位置及恢复说明；身份登记 manifest，操作说明复用 TRIAL。受控写回材料与smoke程序不交作日常版本。本机试用不替代其他平台或真实账号验收，后移能力不自动成为当前前置。

历史K专属启动器依赖本机Electron43；当前统一随包候选已含43.8.6。后续复用隔离构建、摘要／ABI／沙箱及许可材料，旧K专属包不单独成为前置。最终核验运行时、实际包、进程回收和安全存储，不依赖全局Electron或沿用Tauri构建结论。当前环境优先，Ubuntu构建基线作为已有可复用环境，不扩展其他发行版／平台验收。

## 许可、材料与第三方来源

依赖声明按锁文件离线生成，当前记录见[依赖清单](DEPENDENCY_LICENSES.md)、[原文归档与缺项](DEPENDENCY_LICENSE_TEXTS.md)与[第三方声明](THIRD_PARTY_NOTICES.md)。

~~~bash
npm run rust -- metadata --locked --offline --all-features --filter-platform x86_64-unknown-linux-gnu --format-version 1 --manifest-path backend/Cargo.toml > .tools/runtime/license-metadata.json
python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/license-metadata.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata.json --check
~~~

前端依赖范围核对（先用`npm run build`生成对应`dist`；当前worker身份由build:desktop的实际管道预检核对，旧`--binary`模式仅支持历史普通CLI）：

~~~bash
node scripts/audit_frontend_bundle.mjs --output .tools/runtime/frontend-bundle-audit-local-01 --frontend-only
~~~

限定 MPL-2.0 锁源补充可运行 `python3 scripts/package_third_party_sources.py --output .tools/runtime/third-party-sources-local-01`；新本机阶段包自动收录同一补充与 JSON 清单。系统许可原件补充见 `python3 scripts/package_system_license_texts.py --help`；相关材料、范围和缺口见[证据](validation/native-license-scope-2026-10-28.json)。

### worker 解耦与短时测量

普通worker使用默认特性构建，受控写回诊断单独使用`account-write`。当前默认与全特性均无Tauri／WebKit／GTK／DOM解析器依赖；依赖图用`bash scripts/project-env.sh cargo tree --offline --manifest-path backend/Cargo.toml --edges normal,build`核对。旧vendor及源码补充工具仅保留历史包重现证据，不进入当前worker或随包源码材料。

`ANIMEWALLPAPER_DESKTOP_TIMINGS=1` 启动时输出 `desktop_startup_timing`，layout 段记录清单校验，worker_ready 段记录身份核验等待；两段使用宿主毫秒时钟。`desktop_download_read` 仅记录三类下载读取命令与累计次数，每次进程最多60条，无业务参数。分别在空闲和传输时打开下载面板对照，计数上限后重新启动独立测量进程。

主界面首次收到网格预览就绪时记录 Performance mark `anime:first-grid-preview`，其 startTime 相对当前界面导航；可通过开发工具 Performance entries 读取。它表示首次预览就绪，实际可见绘制与整段交互仍须前台轨迹确认。性能诊断沿用独立数据目录与现有启动方式，采样须记同一构建身份。
