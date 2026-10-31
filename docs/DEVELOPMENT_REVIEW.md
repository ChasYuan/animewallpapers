# 维护结论

当前以正式 1.0.2 AppImage 为基线，1.0.3 为本机候选。已交付能力、验证与已接受限制分别见 [README](../README.md)、[STATUS](../STATUS.md) 和 [TODO](../TODO.md)。

继续沿现有调用链定向修复，保留账号隔离、未知写入先核验、有界资源与恢复保护；不因文件体积启动无关拆分。运行与改动匹配的检查，具体见[开发指南](DEVELOPMENT.md#按改动运行检查)。

旧审查过程已从当前入口移除；历史审查见[原文](history/2026-10-26/DEVELOPMENT_REVIEW-2026-10-13.md.txt)，当前架构见[架构说明](ARCHITECTURE.md)。

## 1.0.3 可靠性、性能与登录凭证审查（2026-10-31）

本轮沿登录／安全存储、图片调度／缓存、命令来源与资源许可、SQLite 工作线程／分页、下载提交与恢复链路做源码审查，并修复下面的问题。保留已有未提交的候选修改；未变更依赖、IPC 或业务库／缓存索引版本。验证结果、源码摘要和复现命令见[本轮证据](validation/performance-security-review-1.0.3-2026-10-31.json)。

| 风险 | 原行为 | 修正 |
| --- | --- | --- |
| 高：退出依赖钱包完成 | 先等钱包清理，再撤销内存账号；标记删除失败会提前返回 | 先校验账号代次并撤销会话，再等待持久化锁、删除标记和清钱包；失败继续报错 |
| 高：迟到退出破坏新登录 | 旧请求先删除标记和钱包，再由账号层拒绝代次 | 账号层先拒绝过期／无效请求，持久化层再次核对登录代次，避免清掉更新登录 |
| 中：自动登录标记文件边界 | 覆盖式写入可跟随链接，启动读取无大小限制 | 独占新建、Unix 0600；只从有界普通文件读取有效 ID，拒绝链接／大文件；未勾选记住登录时不额外保留密码序列化副本 |
| 中：高清显示取消占槽 | 高清分支直接等待无取消／截止时间的 `decode()` | 复用现有 load/error／取消路径，高清等待上限 60 秒；Rust 完整图片校验保留 |
| 中：缓存随规模增加的统计与淘汰成本 | 每次写入全表 SUM，批量淘汰逐条提交 | 连接内 TEMP 统计随事务维护，启动重建；批量淘汰共用一次索引事务 |
| 中：缓存替换误淘汰 | 同键替换仍按新增一条和完整正文计费 | 按替换后的净容量计算，排除被替换条目；损坏旧正文被删除时按新增计费 |

已复核的现有保护：凭证只发送到固定源站 HTTPS 地址，禁用重定向、Cookie jar 与凭据 URL；敏感类型 Debug 脱敏、内存使用 Zeroizing；钱包使用管道，不把密码／哈希存入业务库或日志。UI 在发起登录后清空密码框，卸载取消按代次撤销。图片许可、分级、账号作用域与取消代次仍在 Rust 核验；图片正文不经 IPC。资源、数据库和下载沿既有有界队列／工作线程，文件提交与未知写入结果保留原恢复保护。以上是本轮审查范围的结论，不构成完整安全审计或依赖漏洞审计。

缓存连接持有独占锁，TEMP 触发器显式绑定 `main.previews`，只服务本连接；作用域与表名规则已对照 [SQLite 官方说明](https://www.sqlite.org/lang_createtrigger.html#temp_triggers_on_non_temp_tables)核查，事务回滚、重连、损坏和清理路径另有回归覆盖。

仍需真实路径验证：真实账号的重启登录、钱包锁定／拒绝、自然认证失效和账号切换；真实 JPEG／PNG 的高清取消、长程滚动、跨进程冷／热缓存；实际配额填满与磁盘耗尽。原生 WebKit 合成图像与模拟 IPC 不替代这些验收。钱包助手仍有等待边界，退出命令的回执可能等待清理，但内存会话先撤销。本轮交付源码与验证，既有试用程序仍是之前的候选。

## 1.0.3 技术与实现框架复审（2026-10-31）

评审基线为 `codex/1.0.3-browse-preview` 工作树（HEAD `be2791864ee8` 加已有未提交修改），包含截至本次审查的 1.0.3 登录、导航、磁贴、缓存和可靠性修正；不以旧普通试用程序或正式 1.0.2 包替代源码基线。本次只增加评审记录和架构文档入口，不修改业务代码，不启用 Konachan、跨平台功能或真实账号写回。

**结论：保留 Tauri／Rust／Svelte／SQLite 及现有业务模块。模型、持久化和资源生命周期已经有可复用基础，但站点适配与平台适配尚未形成贯穿实现的边界。新增站点和平台前，应先收拢能力判定、各站账号运行状态、文件授权与启动路由；无需重写应用，也不宜直接复制 yande.re 实现再批量替换站点名。**

### 功能覆盖与可复用基础

本次沿各功能入口检查模型、命令、协调层、适配与持久化边界；这是结构性源码评审，不是每条分支的正确性证明。

| 1.0.3 已有功能链 | 可继续复用 | 扩展时主要变化点 |
| --- | --- | --- |
| 标签补全、搜索、筛选、排行、随机、投稿者 | SearchSpec、分页窗口、取消代次、错误分类、API／HTML 有界解析 | 站点查询能力、编码／解析、排行语义、投稿者接口 |
| 网格、预览、详情高清、缩放、返回／前进 | VirtualGrid、Preview、ImageViewer、租约、调度、内存／磁盘缓存、导航快照 | 图片来源与变体许可、平台 WebView 行为；避免新增独立图片通道 |
| 本地收藏、历史、灵感书签、默认主页、导入导出 | Storage 专用线程、事务、整数编码、有界查询、修订与回执处理 | 新站点保存查询的兼容性，导出文件的平台提交能力 |
| 登录、记住登录、镜像、评分、同步历史 | AuthSessions、AccountCollections、持久队列、审阅确认与未知结果核验 | 上层读取器按站隔离、认证传输与评分语义、平台凭证后端 |
| 下载、目录偏好、取消、核验、重试 | Downloads、FileTransaction、任务记录、进度与恢复流程 | 站点可信变体、目录授权及文件提交的平台实现 |
| 设置、主题、密度、共享缓存 | Settings、展示组件、缓存预算与受控清理 | 能力 DTO、设置兼容与平台呈现验收 |
| 快照、恢复副本、启动选择、单实例 | 快照清单、摘要、迁移、恢复前撤销会话与暂停工作 | Linux XDG／AppImage 启动细节与平台无关的数据路由分离 |

值得保留的设计包括 `(site, post_id)` 图片身份、稳定远端账号身份、结构化查询、Rust 统一 HTTP／数据库、图片正文不经过 IPC、可信资源 token、账号及请求代次、下载原子提交和未知写回先读后判。Storage 与磁盘缓存使用各自有界队列；不要为了“统一”而混合业务数据库、可清缓存、下载文件和凭证存储。

### 按扩展影响排序的发现

下表的“高”表示相应扩展前必须解决的结构约束，不表示当前已开放的单站 Linux 功能存在已证实的故障。

| 编号／影响 | 源码事实与证据 | 扩展风险及建议 |
| --- | --- | --- |
| R1／高：账号上层仍为单会话 | [AccountReader](../src-tauri/src/providers/account_read.rs) 的 ReaderState 只有一份 active、pending、revision、scan 和 review；supported 拒绝 Konachan，recover_abandoned／status_locked 等路径固定使用 Yandere。相对地，[AccountCollections](../src-tauri/src/accounts.rs) 与 [AuthSessions](../src-tauri/src/auth.rs) 已有按站隔离槽位 | 仅解除 supported 限制，无法得到两站独立登录／取消／恢复。建议在现有 AccountReader 内按 Site 持有独立站点运行状态，保留底层账号协调器；认证／读取／评分传输交给站点适配。先覆盖 A 站登录过程中 B 站登录、A 站退出不影响 B 站、迟到回执与各站队列恢复。两个固定站点不要求动态插件注册或重建通用会话框架 |
| R2／高：持久登录同时耦合站点和操作系统 | [login_persistence.rs](../src-tauri/src/login_persistence.rs) 的 helper／secret 固定 secret-tool 和 yandere 条目属性，只有一个 remember-login.enabled；[CheckInput::from_saved](../src-tauri/src/providers/identity.rs) 也固定构造 Yandere | Konachan 和 macOS 都会碰到此处。分离“自动登录策略／代次／标记管理”与“平台安全存储后端”；持久记录带格式版本和站点，钱包条目显式命名作用域，恢复后继续核对稳定远端 ID。兼容读取既有 yande.re 条目，不把旧标记误解释为新站点。不要求同站多账号同时在线；不提供明文回退 |
| R3／高：站点能力散落，尚非完整适配边界 | [query.rs](../src-tauri/src/core/query.rs) 的 validate_list_capability／api_only 含站点部署限制；[providers.rs](../src-tauri/src/providers.rs) 编码 Moebooru 查询并限制预览域，[sample.rs](../src-tauri/src/providers/sample.rs) 限制图片路径／变体；tags、lookup、账号各自再判站点。[disk.rs](../src-tauri/src/resources/disk.rs) 的 valid_url 只按 Yandere 校验预览；[download-state.ts](../src/lib/download-state.ts) 的预算／重试也限制 yandere | 增加一个站点会同时改 Core、Provider、Resources、UI，容易出现“列表可读、图片不可读、重试被拒绝”的半开放状态。将通用 SearchSpec 输入合法性保留在 Core；部署能力、查询编码、解析及可信 CDN 规则由站点适配拥有。后端输出可序列化的能力说明，UI 据此展示；Rust 仍重新校验每次请求。缓存接受 Rust 已核验的资源描述与结构化键，不自行选择 Yandere 校验器；不得简单把 CDN 放宽为任意 URL |
| R4／高：平台边界超过 platform.rs 的范围 | [platform.rs](../src-tauri/src/platform.rs) 的目录选择仅 Linux；[DirectoryGrant](../src-tauri/src/downloads/directory.rs) 的 access／identity 在非 Linux 拒绝，并使用 /proc/self/fd 锚定目录；[DirectoryIdentity](../src-tauri/src/storage/download_directory.rs) 持久化 device／inode；磁盘缓存借用 Downloads 的 DirectoryGrant。恢复选择与子进程启动另散布在 lib.rs 和 [profiles.rs](../src-tauri/src/storage/snapshots/profiles.rs) | macOS 不是只补目录对话框就能交付。把经过验证的目录句柄／身份核验／不覆盖提交收拢到平台文件模块，下载、缓存、导出通过该模块操作；保留 Linux 现有安全性质。将数据／缓存根目录解析与业务恢复流程解耦，XDG／AppImage 子进程逻辑留在 Linux 启动实现。新增平台应独立核验目录替换、权限撤销、文件已存在、崩溃残留，不用普通字符串路径代替许可 |
| R5／中：Commands 知道资源内部结构 | [read_list_posts](../src-tauri/src/lib.rs) 在获取列表后直接锁 Resources.entries，维护 posts／samples／jpegs／originals 多张表并签发 token；[Resources](../src-tauri/src/resources.rs) 暴露 client、generation、entries 等内部对象。导航／收藏／保存图片入口也依赖同一资源所有者 | 新列表来源或新变体需要调用者重复维护多表和锁顺序。优先增加 Resources 内部的“注册已校验列表／单图”操作，把状态更新及许可一致性收回资源层，Commands 只编排。随后按业务域移动命令／启动／诊断代码。lib.rs 当前 5503 行包含大量测试特性代码，行数本身不构成重构理由；直接访问内部不变式才是调整依据 |
| R6／中：UI 的可复用组件多于可复用动作 | [App.svelte](../src/App.svelte) 同时维护查询、分页、导航快照、设置保存和弹层；[AccountLogin](../src/lib/AccountLogin.svelte) 与 [AccountRead](../src/lib/AccountRead.svelte) 各自编排登录／退出／状态刷新；[ViewerAccountScore](../src/lib/ViewerAccountScore.svelte) 也维护账号读取及代次。投稿者 [IPC](../src-tauri/src/lib.rs) 只收 name，[Provider](../src-tauri/src/providers/uploader.rs) 固定 yande.re/user.json | 新增站点时 UI 条件与取消顺序容易各自演进。把浏览会话、账号会话、下载动作的现有流程逐步移到小型业务控制模块，组件继续管理布局／焦点／输入；优先抽取重复动作，不先拆所有页面。投稿者请求补 Site 作用域，迟到结果匹配站点与名称。Rust 继续是业务权威，前端控制模块不复制同步状态机 |
| R7／中：DTO 与能力语义易漂移 | [contracts.ts](../src/lib/contracts.ts) 手写对应 Rust DTO；ImageVariant 的 downloadAvailable 同时被 [viewer.ts](../src/lib/viewer.ts) 用于判断可查看性，查看／下载预算分别在 TS、Provider、Resources 中表达；[core/image.rs](../src-tauri/src/core/image.rs) 也包含源站 RawImageMetadata 解析字段 | 增加站点／格式时，“存在该变体、已验证可下载、平台可显示”需要明确区分。保留现有公共字段兼容，在实际扩展时增加明确的查看／下载能力及不可用原因，预算由 Rust 权威判定，UI 用同一结果解释。先用 Rust 序列化样本与 TS 校验交叉测试主要 DTO／错误回执，再根据维护成本决定是否引入类型生成；不为了本次评审新增依赖。RawImageMetadata 更适合随 Provider 解析迁移，Core 保留规范化模型 |
| R8／中：编译矩阵与行为验收之间仍有缺口 | [CI](../.github/workflows/check.yml) 已配置 Ubuntu／macOS、全特性 Clippy、默认 Rust 测试和 no-bundle Release；未在该流程执行全特性 Rust 测试，也未提供 macOS 完整原生功能验收。当前 [TODO](../TODO.md) 保留真实钱包、长程缓存及平台交互未验项 | 不能将已有 macOS job 等同于跨平台可用，也不应声称项目完全没有跨平台检查。扩展时保留平台编译，并将默认与实际启用特性测试纳入相应门禁；站点契约、公共业务行为、平台文件行为及原生 GUI 各自验证。Konachan 挑战页／无权限必须报明确错误，离线夹具不证明部署可用；网络受限时仍可完成共享层隔离测试 |

### 建议的依赖方向与接口范围

目标是对现有模块调整所有权，以下名称表示职责建议，不是已经存在或已实现的 API。

```text
Svelte 组件 → 浏览／账号／下载的前端动作模块 → typed IPC
                                                    ↓
                                      Commands 校验并调用已有用例
                                                    ↓
                  Browse／AccountCollections／Downloads／Recovery
                    ↓                ↓                 ↓
             站点适配入口         Storage         平台文件／凭证／启动
                    ↓
           已验证元数据与资源描述 → Resources → 受控图片协议
```

Core 提供规范化身份、查询和业务 DTO；适配层依赖 Core，不让通用模型反向依赖某站点 HTTP 实现。Storage 保持事务与持久化职责，不直接发送站点请求。Resources 管许可、资源注册、租约、取消、调度和缓存；Downloads 管任务、提交与恢复，通过资源接口取得可信正文，不修改资源内部表。平台文件能力是 Downloads／缓存／导出的共同依赖，不再归属下载业务内部。

站点边界建议提供五组有限操作：能力／查询校验，列表／标签／投稿者读取，图片资源校验，身份认证，账号集合／评分读写。两个站点可以先用显式枚举分发和具体实现；遇到共享测试或传输替换需求时再引入窄 trait。复用 Moebooru 的已验证编码与解析函数，各站保留独立端点、能力、认证和 CDN 校验；“同一上游”不意味着同一部署契约。

能力说明至少要表达查询组合限制、API／HTML 路径、分页与随机的结束语义、账号读取／写入状态、图片查看／下载变体。平台能力另表述目录选择、持久目录许可、安全存储、恢复启动、系统打开；两类能力不要合成简单的 enabled 开关。静态能力与当前钱包锁定、网络失败等运行状态分别建模，按钮提示不能替代后端最终校验。

Tauri 官方分别说明 Linux 使用 webkit2gtk、macOS 使用 WKWebView，因此 UI 代码复用仍需要各平台原生呈现与输入验证，见[WebView 说明](https://v2.tauri.app/reference/webview-versions/)。官方 [Dialog](https://v2.tauri.app/plugin/dialog/) 可作为跨桌面选择器的候选，但它返回路径，不代替本项目的目录许可与文件提交校验；本轮不引入插件。

若 Konachan 需要独立认证窗口，应在设计窗口时就限定权限。Tauri 的自定义 invoke_handler 命令默认对应用窗口／WebView 开放，不能据 main-local 的空 permissions 推断其他窗口没有自定义 IPC；参见[官方能力说明](https://v2.tauri.app/security/capabilities/)。保留当前远端来源隔离，新增窗口只开放所需桥接；不把网页挑战通行视为账号认证，不读取日常浏览器凭据，不引入常驻自动化浏览器。

### 分步调整与验收

以下为建议执行顺序，不代表本轮已授权或完成实现，不作为新的长期自动任务。

1. **扩展前的小范围边界整理。** 先将列表资源注册收回 Resources，建立后端站点／平台能力输出，再收拢重复的前端账号动作。保持现有 yande.re 行为、token／代次及数据格式兼容；验证搜索／翻页／导航／详情、迟到取消、资源释放和设置回执。
2. **Konachan 匿名浏览接入。** 在现有 Provider 内补站点实现，独立核实列表、标签、详情／投稿者与 CDN；按已验证能力开放筛选、排行及变体。复用同一网格／详情／下载链，验证两站相同 post_id 不冲突、缓存冷／热命中与损坏重取、站点切换取消及保存查询恢复。站点契约阻塞时停在明确不可用状态，不放宽安全边界。
3. **Konachan 账号接入。** 完成每站 ReaderState、持久登录作用域和认证适配后，再开放账号读取；评分／收藏耦合独立核实。模拟跨站登录、退出、迟到、未知回执和持久队列后，真实只读与写回按各自授权验收；不以匿名浏览成功开放写入。
4. **macOS 落地。** 复用同一业务用例，补平台目录许可／安全存储／启动恢复实现和平台打包配置。分别验证普通启动、图片协议与输入、选择与重启恢复目录、下载不覆盖、钱包拒绝／锁定、快照及恢复副本；完成迁移／回退和实机验收后才声明支持。Windows 若后续明确，也沿同一边界评估句柄／路径／WebView 差异，不在本轮预建。

抽取过程中先用现有回归保护行为；共享模型／IPC 或跨模块集成变化时按开发指南运行完整离线回归。结构调整本身不应顺带改写原迁移、扩大图片预算或新增写回行为。新增持久格式需要版本化兼容，当前已至迁移 020；新格式无法被旧版读取时明确恢复备份的回退方式。

### 本次检查范围与限制

核对了 Git 状态、最新候选差异、README／STATUS／TODO、需求与源站契约文档、Rust／前端清单、Tauri 配置／capabilities、CI，以及上述功能的主要源码边界；源码链接指向当前文件，后续修改以新源码为准。核查了 Tauri 官方 WebView、能力和 Dialog 文档。本轮仅为源码／设计与文档检查，没有重新运行应用测试、构建、真实源站请求或跨平台实机验收；上一节已有测试数字仍只属于原审查批次。发现属于扩展风险与维护建议，不把未启用能力记为当前产品缺陷，也不宣称已完成全仓逐行安全审计。

## 1.0.3 框架准备实施（2026-10-31）

按用户后续授权落实上述评审的准备工作，保留原有未提交 1.0.3 实现。Konachan 的网络、认证、CDN 和写回实现保持关闭；未新增其他平台后端、依赖或 SQL 迁移。实现说明见[架构](ARCHITECTURE.md#103-扩展边界准备)，本轮实际检查及源码身份见[证据](validation/security-framework-preparation-1.0.3-2026-10-31.json)。

| 原发现 | 已落实的准备 | 后续接入仍需做什么 |
| --- | --- | --- |
| R1 | AccountReader 每站独立状态／锁，恢复按状态所属站点；既有账号协调器、队列和取消机制复用 | 在 Provider 层实现该站认证／集合契约，并通过真实双站账号验收 |
| R2 | 自动登录每站锁／标记／代次；平台凭证后端分离；凭据 v2 带版本与站点，兼容 yande.re v1 | 新平台安全存储后端及钱包锁定／拒绝实机验证；真实账号测试仍待验 |
| R3 | 独立站点能力与查询策略；UI／历史／补全／下载复用能力；列表／CDN 显式分发，缓存不再固定校验 yande.re | 新站点查询、解析与可信 CDN 契约；不能只把能力开关设为 true |
| R4 | 目录许可／身份／不覆盖发布归平台文件模块；数据路由、实例保护与 XDG／AppImage 启动归平台启动模块 | macOS 目录许可／凭证／启动后端与打包及实机验收；当前非 Linux 未支持分支继续拒绝 |
| R5 | 列表登记归 Resources，内部表私有；原有诊断移入资源子模块或受限辅助入口，普通命令不维护内部多表 | 后续新来源沿统一注册入口增加资源，不直接操作内部表 |
| R6 | 公共账号 IPC 与回执校验、导航分页恢复、下载提交动作分离；投稿者回调及 IPC 传 Site | 新增交互扩展这些有限动作；组件仍保留布局、焦点和各自迟到代次，无全局状态框架 |
| R7 | 图片预算由 Rust 权威定义；自动序列化独立查看能力；源站原字段解析移出 Core；脱敏 Rust／TS 交叉契约测试 | 后续改变 DTO 时更新生成样本并跑双侧测试；旧图片夹具的兼容判定仍保留，不成为安全边界 |
| R8 | CI 加入全特性 Rust 测试；补充隔离、兼容、资源登记、DTO 与原生合成场景 | CI 实际执行、真实源站、平台实机和长程性能证据独立取得，不外推本机离线结果 |

UI 初始化失败只允许重试，不触发数据库恢复或列表请求；投稿者资料的迟到结果按站点和名称匹配。前端账号回执回调只捕获站点，不在等待回执的动作帧中保留登录输入对象；Rust 凭据直接解析为 Secret，避免通用中间值额外保存密码副本。新凭据格式的旧版回退需重新登录，详见[兼容说明](UPGRADE_RECOVERY.md#103-框架准备的凭证兼容性)。

本轮完成的是共享实现边界与离线可验证的准备，不包含 Konachan 接入、macOS 功能交付、真实钱包验收或新的普通试用程序。继续沿这些边界扩展，不以新增站点为由复制整套账号／下载／缓存协调器。
