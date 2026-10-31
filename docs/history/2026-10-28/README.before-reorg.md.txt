# animewallpapers

用于 yande.re／Konachan 的本地桌面图片客户端，采用 Tauri 2 + Rust、Svelte 5 + TypeScript + Vite、SQLite。当前已有本机阶段包，优先完成 yande.re／CachyOS／KDE／Wayland／x86_64 可日常使用的正式版。

## 当前目标与进度

首版主线：**搜索 → 热门浏览 → 账号收藏读取 → 同步写回 → 下载**。本机账号收藏读取已按用户决定接受，接续安全写回，再收口界面美化、日常稳定、安全恢复与正式版本包；账号条件不足时先推进界面。首版允许仅内存登录，专项性能调优放到使用后按反馈进行，仍保留基本响应与资源保护。Konachan、AppImage跨发行版／GNOME、Mac ARM64及P1增强后移，壁纸暂缓；进度、工期与验收以[TODO](TODO.md)为准。

当前可有限试用：搜索／补全／筛选、虚拟网格、低分辨率及有界Sample／JPEG／静态PNG原文件高清查看、本地收藏／按需本页缩略图／历史／保存搜索、两站v1导入导出／Linux本次运行自选导出目录、预览缓存、四周期有限热门、yande.re内存只读会话与分批镜像／有限单图核验、普通预览／API限定Sample、专用JPEG与有界JPEG／PNG原文件保存、Linux自选目录／明确记住与持久下载记录、本体单实例、快照／隔离恢复演练及持久恢复副本／Linux独立窗口、明确审阅后的下次启动选择／返回与选择失效恢复页。

JPEG原文件保存上限为16MiB；Sample、专用JPEG和PNG原文件仍为8MiB。JPEG原文件查看上限16MiB／6144单边／24Mi像素；其他高清查看保持8MiB／4096／16Mi像素。保存与查看能力分别判断。

下载记录达到容量上限前，可审阅并确认清理已核验完成历史；每批最多24条，图片文件与未决任务保留。

下载面板可记住预览／Sample／JPEG／原文件作为快捷保存类型。详情的快捷保存按钮与Ctrl／⌘+S使用该选择，不可用时提示；首次默认预览，同名文件不覆盖。

账号收藏可明确启动连续读取：沿原两页／48条批次串行推进、批间1秒，底栏可停止，关闭后不继续。短页、错误或镜像容量上限即停止，不自动重试、不据缺项删除；容量以账号面板显示为准。E阶段包为10000条，当前工作区已沿用26日准备的24000条有界窗口，未据此宣称全量读取；本机当前读取已接受，实际使用有问题再补。当前E阶段包与使用步骤见[试用说明](docs/TRIAL.md)。

首版尚缺生产写回、账号失效／隔离边界、界面及实体操作收口、当前支持范围的升级恢复与正式包验收。WebView资源增长仍是已知风险：专项归因、精确性能预算、大规模／物理掉电与跨平台验证后移；若代表性使用出现持续卡死、崩溃或资源耗尽，必须修复。现有高清／格式上限继续保留。普通Release状态及旧搜索压缩快照限制见[试用说明](docs/TRIAL.md)；当前阶段包尚非正式版。

## 后续工作从哪里开始

工作区源码已补64位身份、输入／键盘落点、详情预览重读、标签搜索、保存任务入口与下载列表等交互收口，并在准备当前图片的受控审阅入口、普通版本能力关闭与恢复／许可证据；尚未收入现有普通Release或E／D包。当前主交付、有效产物与外部等待集中见[TODO第2节](TODO.md#2-下一轮起点)。

2026-10-28已清理旧验证程序副本及重复解压阶段包；压缩归档、报告／截图、测试数据库与日常数据保留，历史报告中的部分程序路径不再存在。保留范围和复测方式见[开发基准](docs/DEVELOPMENT_BASELINE.md#2026-10-28旧验证产物清理)。

日常接续先读[TODO的下一轮起点](TODO.md#2-下一轮起点)，按任务卡接续一项主交付，再核对第3节所需条件及对应第4节任务；受控写回须接续普通产品入口，等待时先做主线离线集成准备，再按既定恢复／许可顺序补位。候选冻结后只修发布阻断，放行门槛见TODO第5节。专项文档按任务读取，历史审查／日志用于追溯，不覆盖当前任务。

| 需要了解的内容 | 入口与职责 |
| --- | --- |
| 当前任务、阻碍、依赖和验收 | [TODO](TODO.md)：唯一任务清单，保留全部 M0–M5 ID；先读“下一轮起点” |
| 首版进度与剩余多久 | [阶段进度基线](TODO.md#7-首版进度与剩余工作量)：本机／长期进度条、工作量区间、假设与阻碍；每阶段按[仓库规范](AGENTS.md#阶段进度与剩余时间)更新 |
| 当前开发审查与收口风险 | [整体审查](docs/DEVELOPMENT_REVIEW.md)：账号关键路径、交付流程调整、检查入口与用户协助；当前任务仍以TODO为准 |
| 功能范围与用户决定 | [需求对照](REFERENCE_REQUIREMENTS.md)：R01–R25、当前／增强／暂缓／长期目标 |
| 真实源站能力与语义 | [源站审视](SOURCE_ADAPTER_REVIEW.md)：逐能力矩阵、契约边界和复验要求 |
| 已有验证证据 | [验证索引](docs/validation/README.md)：按领域查报告，区分模拟／真实请求／可见交互 |
| 日期与开发经过 | [开发日志](docs/DEVELOPMENT_LOG.md)，[Git记录](docs/GIT_PROGRESS.md) |
| 工具链、环境、数据与清理 | [开发基准](docs/DEVELOPMENT_BASELINE.md) |
| 模块与数据／安全约束 | [架构](docs/ARCHITECTURE.md) |
| 使用与界面 | [试用说明](docs/TRIAL.md)，[界面对齐](docs/UI_ALIGNMENT.md) |
| 隐私、升级与版本变化 | [隐私与本地数据](docs/PRIVACY.md)、[升级恢复指引](docs/UPGRADE_RECOVERY.md)、[变更说明](CHANGELOG.md)；帮助内有简明指引，完整首版仍按TODO验收 |
| 专项设计 | [Konachan会话候选](docs/KONACHAN_SESSION_PLAN.md)，[收藏格式v1](docs/LOCAL_FAVORITES_FORMAT.md) |
| 旧参考与原文 | [参考资料](reference/README.md)，[整理前快照](docs/history/README.md) |

文档按事实变化更新，避免在多处维护同一状态：

| 发生变化 | 更新位置 |
| --- | --- |
| 交付状态／阻碍／下一动作、进度或工期 | TODO对应任务／第2–3节／第7节；日志简记实际检查与边界 |
| 用户范围决定、P1纳入或后移 | REFERENCE_REQUIREMENTS记录决定；TODO同步任务和估算 |
| 真实源站契约或能力证据 | SOURCE_ADAPTER_REVIEW与对应专项报告／验证索引；不覆盖旧批原始结果 |
| 模块职责、持久模型、资源或安全不变式 | ARCHITECTURE；相关任务和风险验证同步 |
| 工具链、专属路径、安装／测量操作变化 | DEVELOPMENT_BASELINE；日常检查命令变更才改本README |
| 可用入口、试用产物或数据恢复操作 | TRIAL；README只保留可用范围摘要和入口 |
| 实际提交／远端同步／CI／发行 | GIT_PROGRESS按核验结果记录；授权与本地检查不能代替远端结果 |

常规迭代只更新受影响文档；日期报告是历史证据，修正事实错误须注明依据。不要新建另一份任务清单或逐轮审查报告。

## 本机开发与试用

版本与安装边界见开发基准。本机已有项目专属Node／npm，先按[开发基准](docs/DEVELOPMENT_BASELINE.md#安装与日常运行)将`.tools/pinned-node-bin`加入当前shell的PATH；已有兼容环境时无需重复安装。日常开发：

~~~bash
npm run check
npm run tauri -- dev
~~~

需要交付最新本机试用产物时：

~~~bash
npm run tauri -- build --no-bundle -- --locked --offline
bash scripts/run-trial.sh
~~~

前端独立运行使用 npm run dev；浏览器页面没有完整 Tauri IPC，不直接访问源站。新启动默认离线；yande.re示例页点击“浏览源站图片”可明确开启实时读取，也可在设置切换数据／连接方式。首次分级默认 All，选择即时生效并持久化，重启仍须手动开启实时读取。

试用启动器使用项目专属数据目录与进程级 NVIDIA／Xwayland 兼容变量，不改系统配置。快照包、本机运行方法、数据保留与未开放功能见试用说明；包在忽略目录，仅本机可用，未发布。

## 按改动运行检查

帮助可展开“程序标识”，与包清单核对相同版本号的具体程序；普通Linux构建也支持`.tools/target/release/anime-wallpaper --build-info`，只输出实际运行文件的版本／字节数／SHA-256，不启动窗口或业务存储。

本地迭代先检查受影响范围；同一主交付的连续修改合并收尾，检查通过后只因新增改动、失败或疑点重跑。集成／阶段交付前完整离线回归，正式产物按场景构建。范围不明时扩大检查，不能只看文件扩展名而漏掉依赖方。

| 改动／场景 | 本地检查与扩大条件 |
| --- | --- |
| 纯文档 | 差异、事实、变更链接；不跑应用测试／构建，不扫描未变化的全仓库文档 |
| Svelte／TypeScript | `npm run check`＋受影响测试组；共享查询／DTO、持久化或 IPC 变化同时检查 Rust 与调用方；交互变化验证相关原生 GUI 流程 |
| Rust 业务逻辑 | 修改时跑相关单元／集成测试；主交付收尾保留 fmt 与严格 Clippy；跨模块、依赖或影响不明时跑完整 Rust 离线组，不固定重跑无关前端组 |
| 数据库／账号／取消／写入恢复 | 覆盖旧库升级、数据保留、身份隔离、迟到／超时／中断等受影响风险；迁移与共享存储变化跑完整 Rust 组，生产链路仍需真实场景验收 |
| 验证／测量脚本 | 改动脚本语法与相关 `test:performance`／`test:validation`；这两组测试统计／验证工具，不等于应用性能测量或 GUI 验收 |
| 构建配置／依赖／CSP／资源／权限 | 相关静态检查、完整受影响语言测试、正式构建及受影响运行路径；锁文件与工具链变化核对环境 |
| 源站契约／GUI／性能 | 新能力、相关实现变化、疑似部署变化或未满足验收时定向复验；保留日期与环境边界，不把历史结果当当前成功；不可用条件未变化时不反复探测 |
| 集成／阶段交付 | 完整前端与 Rust 离线回归；本机试用产物用普通 Release，性能／稳定性和安装包按 TODO 场景实测；各平台证据分别记录 |

测试组只在 [package.json](package.json) 维护；完整前端／工具检查使用统一入口，CI也调用它，新增`test:*`组自动纳入。日常仍按依赖选择单组，不默认全跑。工具组为`test:performance`、`test:validation`和`test:workflow`，其余为前端组。Linux／Mac 的Rust离线检查和原生构建继续见 [check.yml](.github/workflows/check.yml)。

~~~bash
npm run check:offline -- --list # 只列计划，不执行
npm run check:offline           # 类型检查＋全部前端／工具组，失败停止
npm run check:offline -- frontend # 类型检查＋前端组
npm run check:offline -- tools    # 仅验证／测量／流程工具组
~~~

此入口不包含Rust、构建、真实源站或GUI验收；集成／阶段交付仍须按下列命令完成Rust完整回归。不要在`test:*`组内调用`check:offline`或添加聚合所有测试的`test:*`组，以免递归或重复执行；新工具组须同时登记到`scripts/check-offline.mjs`的工具分类。

~~~bash
# Rust 主交付收尾；完整回归去掉测试过滤，包含单元与集成目标：
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
# GTK3兼容安全补丁：来源完整性与Linux优化回归
python3 scripts/verify_vendor.py
npm run rust -- test --release --locked --offline --manifest-path src-tauri/Cargo.toml --test glib_variant
# 账号集合修改时可先跑这组；不是完整回归的替代：
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --test account_collections
~~~

前端与 Rust 检查可并行，共享 Cargo target 的命令顺序执行。复用现有工具、依赖与增量缓存；首次安装、缺依赖、可见冒烟／性能测量按开发基准与对应报告操作。Tauri 配置的 `beforeBuildCommand` 已执行 `npm run build`，同一构建流程不再提前重复执行；不将 `smoke-test` 构建交作普通试用。

依赖许可证声明清单按锁文件及实际包清单离线生成；当前记录见[依赖清单](docs/DEPENDENCY_LICENSES.md)、[许可原文归档与缺项](docs/DEPENDENCY_LICENSE_TEXTS.md)，原图标／新增解码依赖声明见[第三方声明](docs/THIRD_PARTY_NOTICES.md)。生成命令：

~~~bash
npm run rust -- metadata --locked --offline --all-features --filter-platform x86_64-unknown-linux-gnu --format-version 1 --manifest-path src-tauri/Cargo.toml > .tools/runtime/license-metadata-security-2026-10-27.json
python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/license-metadata-security-2026-10-27.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata-security-2026-10-27.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata-security-2026-10-27.json --check
~~~

需要核对特定普通Linux构建的前端依赖范围时，保留该次构建的`dist`，再执行下列命令。工具在内存重建，要求现有输出逐字节一致且文件身份／时间属性保留；只读核对程序标识，不改写`dist`或旧包。报告列出模块图中的npm包、虚拟生成代码与构建器版本，不替代完整许可／原生和系统库审视。新目录不可复用；风险测试已纳入`test:validation`，本批[范围证据](docs/validation/frontend-bundle-2026-10-20.json)。

~~~bash
node scripts/audit_frontend_bundle.mjs --binary .tools/target/release/anime-wallpaper --output .tools/runtime/frontend-bundle-audit-local-01
~~~

离线准备限定的第三方源码补充可运行`python3 scripts/package_third_party_sources.py --output .tools/runtime/third-party-sources-local-01`。复用当前Linux依赖清单中5个声明MPL-2.0的锁定源包（cssparser、cssparser-macros、dtoa-short、option-ext、selectors）、已验证glib补丁树和原声明，创建确定性归档／摘要；清单／锁／包字节或范围不一致则拒绝。新本机阶段包会自动收录同一补充及JSON清单，旧包原件不变；不包含应用自有源码、其他依赖或系统库，不代表完整发行审视。相关原件／路径／容量／一致性检查已纳入`test:validation`；[本批来源与范围](docs/validation/third-party-sources-2026-10-21.json)。

### 一项主交付的执行节奏

1. 开始时核对工作区、TODO 当前任务和相关实现，说明交付与风险；未变化的历史、远端和环境信息复用已有记录，不把重新搜集资料当作前置步骤。
2. 连续实现期间先用相关测试定位问题；修复失败后重跑失败组及受影响依赖方。代码仍在变化时不反复执行整套收尾检查；前端与 Rust 的独立检查可并行，避免共享 Cargo target 争锁。
3. 主交付收尾按上表完成静态检查、风险回归和必要验收，简记实际结果与未验范围；只有进入集成／阶段交付时才运行完整离线回归并按需要准备普通 Release。相关性能改动仍及时测量。
4. 阶段／主交付结束报告本机与长期目标进度条、变化依据、剩余工作量区间／置信度及影响工期的阻碍；更新TODO第7节基线，日志简记当时估算。小修沿用最近基线，文档整理不提升功能进度。

复用结果须说明其覆盖的代码／配置与环境范围，不能用修改前的通过结果证明修改后的受影响行为。新增测试优先覆盖可观察的失败、边界和恢复，不为低风险文案或实现细节机械增加测试。常规迭代不生成试用包、二进制摘要或全仓库链接报告；交付产物与专项验收再保留对应证据。

### 关键节点构建与打包验证

普通Release构建、阶段包归档和安装／升级验证分别按需要触发，不在每轮修改、主交付结束或额度暂停前自动执行。多个连续小修合并到一个可试用节点；开始前说明这次要验证什么、为何现有产物不足。

| 节点 | 最小必要验证 |
| --- | --- |
| 日常功能／界面小步、文档、测试脚本 | 按改动运行类型／静态检查和相关测试；交互变化按需定向GUI验证，不默认构建普通Release、打包或跑升级 |
| 一批功能可集中试用，且用户已确认可参与 | 合并改动后准备一个普通Release及必要阶段包，验证实际变化的端到端路径；用户尚未准备好时继续实现与自动化，不预先反复出包 |
| 原生依赖、构建配置、权限／资源加载等变化需要验证最终构建行为 | 构建对应普通Release并验证受影响启动／运行路径；仅因这些变化不默认执行整套归档、运行库采集和升级实验 |
| 启动器、包材料、安装路径、升级／迁移／恢复链路发生变化 | 运行相关打包工具回归；需要实际产物时只补受影响的包核验或隔离升级／恢复。应用构建未变且身份匹配时复用现有普通程序 |
| 正式候选版／发行前 | 冻结候选，完整离线回归、普通Release和产物核验，完成当前支持范围的启动／升级／恢复与真实日常验收；后续修复按影响复验，不自动推翻全部有效证据 |

日常CI的原生编译检查继续保留，编译通过不代表已交付阶段包或安装验收。运行库采集、摘要与归档核验只在相应产物或证据绑定发生变化时更新；兼容性证据须匹配相关依赖／环境，不能沿用不适用的旧结果。用户协助的具体内容与等待状态只维护在TODO第3节。

## 协作与维护

开发前读本仓库 AGENTS.md、README、TODO，再按任务读取相关章节；连续任务复用未变化的上下文。收尾仅更新变化的 TODO 摘要／缺口／下一步，日志简记改动、检查及限制；常规离线检查不另建报告，真实契约、GUI／性能／平台或复杂恢复证据按需写报告并登记索引。范围变化更新需求对照，契约变化更新源站审视；README仅在入口、可用范围或命令变化时更新，同一结果不在多份文档重复展开。提交、推送、合并和公开发行按现有授权规则执行，实际Git操作及本地／远端对应关系在Git记录中维护。

### 阶段包可选运行库元数据

已有采集器生成的原始 `.tools/runtime/system-runtime-*.json` 可随同一普通程序打包：

```bash
python3 scripts/package_trial.py --binary .tools/target/release/anime-wallpaper --output .tools/trials/animewallpapers-local-trial-2026-10-22-c --date 2026-10-22 --system-runtime .tools/runtime/system-runtime-2026-10-22-c.json
```

该命令为已完成C包的复现记录，输出目录须不存在；旧包不覆盖。参数可省略。材料须为当前采集器与同程序生成的完整原始结构，工具拒绝摘要错配、部分结果及自由／链接路径，原始字节以 `system-runtime.json` 入包并由manifest绑定。不包含系统库二进制或许可原文，不替代动态插件／子进程、完整许可和跨发行版审视；当前包和接续状态见[TODO](TODO.md#2-下一轮起点)。


### 本机运行库许可原件补充

需要审阅当前程序对应的系统许可原件时，可复用既有采集器生成匹配的快照，再离线生成独立材料。工具只核对包版本／清单、库与许可字节，不复制系统库二进制、不执行目标程序；包元数据仅导出包名／版本／许可声明及原始摘要，不含安装时间、反向依赖或可选安装状态。包或文件已变化则拒绝，不刷新旧证据。新输出目录须不存在。

~~~bash
python3 scripts/package_system_license_texts.py --binary .tools/target/release/anime-wallpaper --snapshot .tools/runtime/system-runtime-2026-10-27-license-source.json --output .tools/runtime/system-license-texts-local-01
~~~

上述快照仅绑定本次核对的旧普通程序，重建程序或更换运行库后须重新采集。未来在既定打包节点，可在`package_trial.py`的`--system-runtime`参数后加`--include-system-license-texts`，从同版本机包重新生成并绑定许可原件；未提供快照、程序／快照／原文错配均在创建新包前拒绝。默认不附加，不接收任意旧归档。该流程不触发新的构建、阶段包或发布。

[本批材料与边界](docs/validation/system-runtime-2026-10-17.json)：schema2的85个文件条目、82份去重原件，两次归档字节一致；28包未列原文和完整发行审视继续保留。它不替代实际映射／插件／子进程、源码提供或其他平台验收。
