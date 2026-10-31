# animewallpapers

用于 yande.re／Konachan 的本地桌面图片客户端，Tauri 2 + Rust、Svelte 5 + TypeScript + Vite、SQLite 由 Rust 统一管理。当前优先本机 CachyOS／KDE／Wayland／x86_64 原生正式版；Konachan、AppImage／GNOME、macOS 与 P1 增强后移。

工作区正在准备首版后界面／评分更新：默认yande.re当天排行、统一账号入口、详情自动读取与1至3星评分。下文已交付1.0.0范围指原归档；新工作区验证及运行身份以[STATUS](STATUS.md)为准。

## 当前状态

**本机个人自用1.0.0已交付。** 支持yande.re搜索／UTC上传日周月当前总分排行、查看与本地数据、目录下载恢复及显式0↔3评分／收藏。普通成功／未知／冲突／取消恢复、真实本机备份恢复、150%／Fcitx5 Rime、窗口与新排行实体流程及最终包隔离升级通过。真实第二账号／已连接会话认证失效保持用户已接受的未验限制；30分钟项用户暂OK，实际约11分钟反馈正常。长期双站／跨平台等后移项不记通过。身份、限制及接续见[STATUS](STATUS.md)，任务矩阵见[TODO](TODO.md)。

当前为个人自用项目，不上线、无商业目的（2026-10-29用户决定）。许可／公开分发专项后移，不阻挡本机首版；保留既有第三方声明，不为许可调查更换运行时。

WebView 资源增长是已知风险：专项归因、精确性能预算与大规模／掉电矩阵后移；代表性使用出现持续卡死、崩溃或资源耗尽必须修复。现有高清／格式上限继续保留。

## 可用范围

- 搜索／补全／筛选／分页与恢复，日／周／月上传图片当前总分排行（UTC、可翻页，普通入口已验）；旧保存热门兼容；虚拟网格、键盘与深浅主题、密度。
- 查看：预览、Sample、专用 JPEG 与静态 PNG；JPEG 原文件上限 16MiB／6144 单边／24Mi 像素，其他高清 8MiB／4096／16Mi 像素。
- 本地收藏／历史／保存搜索／两站 v1 导入导出、本页缩略图、预览缓存。
- 下载：preview／Sample／JPEG／PNG 原文件；JPEG 原文件保存上限 16MiB，其余 8MiB；同名不覆盖，目录可自选并明确记住；容量上限前可审阅清理已核验历史（每批 24 条，图片与未决任务保留）。
- 账号：yande.re 内存会话、分批／连续读取、退出与401撤销；最新普通版本详情可显式审阅并确认0↔3评分／收藏切换，1／2不支持，未知先核验、不自动重发。旧归档包仍只读。
- 快照／恢复副本、启动选择与受控恢复页；单实例锁。
- 新启动默认离线；在设置或示例页明确点击后开启实时读取，重启仍需手动开启。

账号、下载、保存与查看的具体操作、数据边界和已知限制见 [TRIAL](docs/TRIAL.md)；能力契约见 [源站矩阵](SOURCE_ADAPTER_REVIEW.md)。

## 文档地图

| 内容 | 入口 |
| --- | --- |
| 当前状态、候选身份、阻塞、回退 | [STATUS](STATUS.md) |
| 任务、验收、进度 | [TODO](TODO.md)；逐任务长文 [TODO_DETAILS](docs/TODO_DETAILS.md) |
| 范围与用户决定 | [REFERENCE_REQUIREMENTS](REFERENCE_REQUIREMENTS.md) |
| 源站能力与语义 | [SOURCE_ADAPTER_REVIEW](SOURCE_ADAPTER_REVIEW.md) |
| 证据索引／时间线 | [验证索引](docs/validation/README.md)、[CHRONOLOGY](docs/validation/CHRONOLOGY.md) |
| 开发经过 | [开发日志](docs/DEVELOPMENT_LOG.md)、[Git 记录](docs/GIT_PROGRESS.md) |
| 工具链、数据与清理 | [开发基准](docs/DEVELOPMENT_BASELINE.md) |
| 架构与不变式 | [ARCHITECTURE](docs/ARCHITECTURE.md) |
| 使用／界面／隐私／升级 | [TRIAL](docs/TRIAL.md)、[UI_ALIGNMENT](docs/UI_ALIGNMENT.md)、[PRIVACY](docs/PRIVACY.md)、[UPGRADE_RECOVERY](docs/UPGRADE_RECOVERY.md) |
| 候选与材料清单 | [releases/manifest](docs/releases/manifest.json)、[CHANGELOG](CHANGELOG.md) |

### 文档更新与事实归属

同一事实只维护一处正文，其他入口用链接；日期表示实际核对时间，不因整理文档刷新旧验证日期。

| 事实变化 | 唯一维护位置 | 更新方式 |
| --- | --- | --- |
| 当前活跃项、候选选择、阻塞及解除条件 | STATUS | 原位替换摘要；阻塞带最近证据日期，明确阻挡哪一项交付 |
| 交付顺序、任务卡、整项验收、工期 | TODO 第 2／4–6／7 节 | 保留 ID；第 3 节只说明所需输入，不重复维护阻塞状态 |
| 复杂任务设计与验收细节 | TODO_DETAILS 对应 ID | 历史正文保留；当前设计单独标日期、范围和证据，不回写历史或复制轮次日志；执行顺序仍只在 TODO |
| 产品范围与取舍 | REFERENCE_REQUIREMENTS | 明确决定来源；计划优化不等于变更已承诺范围 |
| 源站契约／架构不变式／使用方法 | SOURCE_ADAPTER_REVIEW／ARCHITECTURE／TRIAL | 仅更新相应事实；历史测试计数留在证据内 |
| 包身份、材料及限制 | releases/manifest.json | 候选节点登记；STATUS 选择当前对象，避免重复摘要串 |
| 验证结论与开发经过 | validation／DEVELOPMENT_LOG | 常规检查只记日志；复杂证据记录产物、环境、方法、结果、限制；索引由脚本生成 |
| 长期执行规则 | 仓库 AGENTS | 只写可重复执行的约束；临时任务、当前路径与日期决定放回上述文档 |

收尾先判断事实是否变化，再更新所属文档及必要入口。历史归档与旧摘要不回写成最新状态；`scripts/check_doc_preservation.py` 是 2026-10-28 整理的历史完整性检查，含当时固定摘要，不作为后续编辑的通用门禁。后续只核对变更文档的链接／锚点、ID／状态、事实一致性和差异。

### 一次交付的最小记录

1. **开始**：先读 STATUS，再定位 TODO 的既有任务卡与证据。确认“用户结果、已有基础、本次缺口、所需前置、验证、停止／重入条件”；信息已齐就复用，不每轮重写计划。
2. **实施**：一个主交付，最多一项独立补验。准备完成、等待输入、产品可用、整项验收分别表达；等待期间只处理会改变交付结论的具体缺口。
3. **收尾**：TODO 原位更新能力和剩余验收，STATUS 更新当前选择及阻塞，日志只记本次变化、实际检查和限制。无新事实的文档不改，不新建重复报告；未授权提交时在全部文档写完后留一个收尾快照。
4. **证据复用**：说明适用源码／配置／程序和环境；区分离线、浏览器合成、原生可见、实体输入、真实账号与跨平台。记录变更影响后复用未受影响证据，不能按报告日期或测试数量宣布整体通过。

状态页的检查时间、证据的取得时间与产品的构建时间分别记录。当前选择引用 manifest 的稳定 ID，完整摘要只在 manifest／快照清单；功能变化才更新能力正文，只有候选节点才整理 CHANGELOG 和发行材料。文件快照只证明保存了文件，不能代替功能验证或可安装包。

## 本机开发与试用

实现前按[架构调用链](docs/ARCHITECTURE.md#按用户动作接通已有链路)找到现有入口，只补本次用户动作的缺口。首版复用当前技术栈、组件、Rust协调器和原生启动器；完成一个可用闭环就集中试用，正式版按TODO放行，不以新增抽象、测试数量或文档数量计进度。

先按[开发基准](docs/DEVELOPMENT_BASELINE.md#安装与日常运行)把 `.tools/pinned-node-bin` 加入当前 shell 的 PATH；已有兼容环境时无需重复安装。

~~~bash
npm run check
npm run tauri -- dev
~~~

需要交付最新本机试用产物时（按关键节点，不每轮出包）：

~~~bash
npm run tauri -- build --no-bundle -- --locked --offline
bash scripts/run-trial.sh
~~~

启动器对应用启用 `GDK_BACKEND=x11`、`WEBKIT_DISABLE_DMABUF_RENDERER=1`，不改系统配置；试用数据在 `.tools/trial-data/{data,config,cache}`，与日常数据隔离。系统打开图片／目录／网页时恢复启动器隔离前的桌面环境，使外部程序沿用原配置与主题。包体身份与当前可用入口见 [TRIAL](docs/TRIAL.md) 和 [STATUS](STATUS.md)。

## 按改动运行检查

本地迭代先检查受影响范围；同一主交付的连续修改合并收尾，只在新增改动、失败或疑点时重跑。集成／阶段交付前完整离线回归。

| 改动／场景 | 本地检查与扩大条件 |
| --- | --- |
| 纯文档 | 差异、事实、链接；不跑应用测试／构建，不扫描未变化的全仓库文档 |
| Svelte／TypeScript | `npm run check`＋受影响测试组；共享查询／DTO、持久化或 IPC 变化同时检查 Rust 与调用方；交互变化验证相关原生 GUI 流程 |
| Rust 业务逻辑 | 修改时跑相关单元／集成测试；收尾保留 fmt 与严格 Clippy；跨模块、依赖或影响不明时跑完整 Rust 离线组 |
| 数据库／账号／取消／写入恢复 | 覆盖旧库升级、数据保留、身份隔离、迟到／超时／中断等受影响风险；生产链路仍需真实场景验收 |
| 验证／测量脚本 | 改动脚本语法与相关 `test:performance`／`test:validation`；这两组是工具测试，不等于应用性能或 GUI 验收 |
| 构建配置／依赖／CSP／资源／权限 | 静态检查、完整受影响语言测试、正式构建及受影响运行路径 |
| 源站契约／GUI／性能 | 新能力、相关实现变化、疑似部署变化或未满足验收时定向复验；条件未变化不反复探测 |
| 代码集成／可运行阶段包／正式候选 | 完整前端与 Rust 离线回归；写回覆盖默认和实际启用的特性配置；本机试用产物用普通 Release。纯文档阶段仍按首行，不触发应用回归 |

测试组只在 [package.json](package.json) 维护；完整前端／工具检查用统一入口，CI 也调用它。

~~~bash
npm run check:offline -- --list # 只列计划
npm run check:offline           # 类型检查＋全部前端／工具组
npm run check:offline -- frontend
npm run check:offline -- tools
~~~

此入口不含 Rust、构建、真实源站或 GUI 验收。集成／阶段交付仍须完成 Rust 完整回归：

~~~bash
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
# 写回集成／候选还需覆盖受控与诊断特性；仍是离线测试，不授权真实发送
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --all-features
# GTK3 兼容补丁与账号集合定向检查
python3 scripts/verify_vendor.py
npm run rust -- test --release --locked --offline --manifest-path src-tauri/Cargo.toml --test glib_variant
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --test account_collections
~~~

前端与 Rust 检查可并行；共享 Cargo target 的命令顺序执行。Tauri 的 `beforeBuildCommand` 已执行 `npm run build`，不重复执行；`smoke-test` 构建不得交作普通试用。

### 关键节点构建与打包验证

普通 Release、阶段包归档与安装／升级验证按需触发，不在每轮修改或主交付结束时自动执行。

| 节点 | 最小必要验证 |
| --- | --- |
| 日常功能／界面小步、文档、测试脚本 | 类型／静态检查与相关测试；交互变化按需定向 GUI 验证，不默认构建或打包 |
| 一批功能可集中试用且用户可参与 | 合并后准备一个普通 Release 及必要阶段包，验证变化的端到端路径 |
| 原生依赖、构建配置、权限／资源加载变化 | 构建普通 Release 并验证受影响启动／运行路径，不默认整套归档 |
| 启动器、包材料、安装路径、升级／恢复链路变化 | 相关打包工具回归；只补受影响的包核验或隔离升级／恢复 |
| 正式候选版／发行前 | 冻结候选、完整离线回归、普通 Release 与产物核验、当前支持范围的启动／升级／恢复与真实日常验收 |

一次试用交付提供一个普通程序／必要归档、一个启动入口、可用范围和限制、数据位置及恢复说明；身份登记manifest，操作说明复用TRIAL。受控写回材料与smoke程序不交作日常版本。首版仍需真实写回闭环，跨平台和已决定后移的增强不进入本机放行前置。

## 许可、材料与第三方来源

依赖声明按锁文件离线生成，当前记录见[依赖清单](docs/DEPENDENCY_LICENSES.md)、[原文归档与缺项](docs/DEPENDENCY_LICENSE_TEXTS.md)与[第三方声明](docs/THIRD_PARTY_NOTICES.md)。

~~~bash
npm run rust -- metadata --locked --offline --all-features --filter-platform x86_64-unknown-linux-gnu --format-version 1 --manifest-path src-tauri/Cargo.toml > .tools/runtime/license-metadata.json
python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/license-metadata.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata.json --check
~~~

前端依赖范围核对（保留该次构建的 `dist`）：

~~~bash
node scripts/audit_frontend_bundle.mjs --binary .tools/target/release/anime-wallpaper --output .tools/runtime/frontend-bundle-audit-local-01
~~~

限定 MPL-2.0 锁源补充可运行 `python3 scripts/package_third_party_sources.py --output .tools/runtime/third-party-sources-local-01`；新本机阶段包自动收录同一补充与 JSON 清单。系统许可原件补充见 `python3 scripts/package_system_license_texts.py --help`；相关材料、范围和缺口见[证据](docs/validation/native-license-scope-2026-10-28.json)。

## 协作与维护

开发前读 [AGENTS](AGENTS.md)、本文件与 [TODO](TODO.md)。收尾只更新变化的 STATUS／TODO 摘要、缺口与下一步，日志简记实际检查；常规离线检查不另建报告，真实契约、GUI／性能／平台或复杂恢复证据按需写报告并登记验证目录。提交、推送、合并与公开发行按授权执行，当前未授权时用 `scripts/snapshot_worktree.py` 留快照。
