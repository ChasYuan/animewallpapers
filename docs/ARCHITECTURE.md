# 当前架构与后续边界

源码复核：2026-10-31。本文件负责当前模块职责、复用入口和设计不变式；执行规则见 [AGENTS](../AGENTS.md)，交付顺序与验收只在 [TODO](../TODO.md)。1.0.2 新增链路见文末；实际验证见当前发行记录。包含逐日实现记录的[整理前完整原文](history/2026-10-29/ARCHITECTURE.before-delivery-rules.md.txt)保留追溯，旧“未实现／待接入”不能直接当作当前缺口。

## 技术与模块

现有工程为 Tauri 2／Rust、Svelte 5／TypeScript／Vite、SQLite；版本以清单与锁文件为准。UI 通过 Tauri 命令使用 Rust 业务模块，HTTP、数据库、文件提交由 Rust 管理。首版继续使用现有模块与本机原生 Release，不以新框架、服务或全局重构为前置。

| 层 | 当前入口与职责 | 开发时复用什么 |
| --- | --- | --- |
| UI | [App.svelte](../src/App.svelte)、[src/lib](../src/lib)：搜索／热门、网格、查看、本地数据、账号与下载面板 | 现有组件、text.ts 文案、分页／回执／代次辅助模块；UI 管交互和展示，不成为业务权威状态 |
| Commands | [lib.rs](../src-tauri/src/lib.rs)：注册命令，校验输入／作用域，调用业务模块并返回有限 DTO | 扩展实际需要的命令与调用方；事务、HTTP、恢复状态机留在业务模块，不为加一个入口重拆全部命令 |
| Core | [core.rs](../src-tauri/src/core.rs)、[core/](../src-tauri/src/core)：身份、SearchSpec、分级、变体、链接及错误模型 | 共用查询与能力校验；不为单次功能建立通用插件系统 |
| Providers | [providers/](../src-tauri/src/providers)：列表／网页／标签／热门、元数据与受限正文，账号读取和受控写回 | account_read/vote.rs 负责审阅与协调接入，collection_check/vote.rs 负责传输／读回适配；实现存在不等于目标部署验收 |
| Resources | [resources.rs](../src-tauri/src/resources.rs)、[resources/](../src-tauri/src/resources)：图片登记、token／租约、代次、缓存、调度与取消 | 缩略图、查看器和保存复用可信资源入口，不另建图片下载器或绕过许可 |
| Storage | [storage.rs](../src-tauri/src/storage.rs)、[storage/](../src-tauri/src/storage)、[migrations/](../src-tauri/migrations)：专用线程、事务、镜像／队列／下载／历史／快照 | 迁移已至 019；已有表与有界读写先复用，持久结构确需变化才新增迁移，不改旧迁移重建用户库 |
| Auth／Sync | [auth.rs](../src-tauri/src/auth.rs)、[accounts.rs](../src-tauri/src/accounts.rs)、[accounts/sync.rs](../src-tauri/src/accounts/sync.rs)：会话隔离、操作许可与持久同步协调 | 已有受控真实0→3→0与恢复；普通详情审阅／确认、记录／核验共用持久协调器，普通原生成功、原状恢复与退出／重启已确认记录保留已验；本批受控丢回执unknown持久化、普通重启只读核验及恢复0已验；真实冲突再次复核及原状恢复已验；其他隔离／恢复待验。不能另写“按钮直接 POST”路径 |
| Downloads | [downloads.rs](../src-tauri/src/downloads.rs)、[downloads/](../src-tauri/src/downloads)：传输、写盘、目录、任务、取消／核验／明确重试 | preview／Sample／JPEG／有界 JPEG／PNG 原文件、目录／版本偏好、进度与重启核验已有，不重建下载框架 |
| Platform／恢复 | [platform.rs](../src-tauri/src/platform.rs)、[instance.rs](../src-tauri/src/instance.rs)、[storage/snapshots/](../src-tauri/src/storage/snapshots)：Linux 选择器／系统打开、单实例、恢复副本与选择 | 复用目录许可、实例锁和副本恢复；实体桌面／跨平台证据独立，代码存在不等于已通过 |

### 按用户动作接通已有链路

先定位调用方和业务终态，再补最短缺口；无需为了层次完整修改每一层。

| 用户动作 | 主要链路 | 修改边界 |
| --- | --- | --- |
| 搜索／看图 | UI → Commands → Core／Providers → Resources → 受控图片协议 | 查询在 Core／Provider，展示在 UI；正文不经 IPC |
| 本地收藏／保存规则 | UI → Commands → Storage → 回执／读回 | 在已有事务内维护修订；回执不明先查结果，不重复提交 |
| 单图评分／收藏写回 | ViewerAccountScore／AccountVote → 受控命令 → AccountReader → AccountCollections 同步协调 → Provider／Storage → SyncHistory | 契约、普通产品接线、恢复验收分步收口；不靠取消诊断保护开放发送 |
| 下载／重试 | UI → Commands → Downloads → Resources／Provider＋Storage → 文件提交 | 复用图片／目录许可、持久任务和提交保护；不从历史 URL 或任意路径重放 |

## 数据与安全不变式

- Post 按站点与图片 ID 标识；账号状态另绑定稳定远端账号 ID。content_rating、aggregate_score、my_vote 分开，投稿者不等同画师。
- 共用结构化 SearchSpec，分级首次 All、持久化且全入口即时生效；unknown 不当 Safe。挑战、解析失败、登录失效不当空结果。真实契约依据见[源站矩阵](../SOURCE_ADAPTER_REVIEW.md)。
- SQLite 专用线程和短事务统一提交业务状态、修订与游标。缓存、收藏、下载、镜像、队列分别管理；清缓存、退出和源站取消收藏均不删本地业务数据。
- 本地 SQLite 64 位身份／修订在 IPC 使用安全数字或规范十进制字符串，前端复用 [local-integer.ts](../src/lib/local-integer.ts)，不先转 JS 数字舍入。库中仍保存整数，本地编码不扩大远端身份契约。
- IPC 只传有限 DTO、资源 token 和目录／操作许可，不传整图 Base64、凭据或任意 URL／路径。Rust 复核账号、分级、身份、代次和许可，前端禁用按钮不替代校验。远端页面无应用 IPC／文件能力；CSP、capabilities 和入口校验共同维持边界，不能仅靠空插件权限推断自定义命令隔离。
- HTTP 使用已核验站点／CDN 路径，凭据只用于对应账号服务，不进入 CDN、URL、普通库、日志或夹具。内存会话重启撤销，未验证安全存储前不提供“记住登录”。
- 镜像按页原子提交，过滤、有限窗口、动态分页及半页失败不成为删除权威。续读保留边界复核、上限与会话约束；取消／退出／重启暂停旧工作，不重放旧会话游标。
- 写入先持久化目标，绑定账号／图片／基准／修订，同图串行；未发送目标可合并。回执不等于已同步，须权威读回。冲突记录仍进入待核验列表并允许再次只读核验；到原基准只暂停，到原目标才确认，不能生成发送许可，新的目标仍须重新审阅确认。超时／取消／丢回执按未知处理，先核验，不自动重发；切账号撤销旧许可并暂停旧队列。
- 首版写回仅 0↔3 与对应收藏切换；评分 2 可作只读冲突证据，1／2／未知基准不写，无映射不直接当 0。短时审阅绑定对象、实例、修订与单调／墙钟期限，提交重新核对；真实操作须有针对性授权，受控未评分证明不代替真实部署验收。
- UI 取消／卸载不代表后台已停止。迟到结果核对代次，租约及并发许可待实际工作结束释放；临时重开图按 token 精确释放。明确提交的保存由应用任务持有，不因查看器关闭误撤销；回执未知不盲目补发。

## 待接入能力的执行约束

本节是改动方式，不是新功能清单。范围与退出条件只在 TODO 维护。

- 优先扩展现有函数、DTO、组件或状态分支。只有实际重复、边界混乱或可证实阻塞本次交付时才抽取公共模块；不提前实现多站通用写回引擎、全局事件总线、新状态管理或常驻服务。
- 先确认权威状态与失败恢复，再接普通入口。最小闭环表达加载、成功、失败／未知及必要取消或返回；已有逻辑直接复用，未涉及模块不陪同重构。
- 诊断优先放既有测试／夹具／测量入口；smoke 与受控诊断不进入普通交付。只为待验风险增加必要观测，不为一个交互再造永久诊断页或报告矩阵。
- 陌生契约调查只回答会改变本次实现的具体问题；证据足够即回到实现。依赖未变不反复探测，已满足的准备不扩成新专项。

## 当前有界实现（不是性能验收预算）

保留既有并发、队列、文件／像素、分页和缓存上限，不为“更快”放宽保护，也不把常量当作性能验收。具体值以源码为准，不在多个计划中重复维护数字表。

| 范围 | 当前权威入口 |
| --- | --- |
| 网络、租约、缓存 | [Resources](../src-tauri/src/resources.rs)、[scheduler](../src-tauri/src/resources/scheduler.rs)、[disk](../src-tauri/src/resources/disk.rs) |
| 前端图片加载／解码 | [preview-queue](../src/lib/preview-queue.ts)、[preview](../src/lib/preview.ts) |
| SQLite 队列与镜像容量 | [Storage](../src-tauri/src/storage.rs)、[mirror](../src-tauri/src/storage/mirror.rs)；当前队列32项、镜像每账号24000条，旧包上限见对应证据 |
| 下载与高清查看 | [Downloads](../src-tauri/src/downloads.rs)、[manager](../src-tauri/src/downloads/manager.rs)、[viewer](../src-tauri/src/resources/viewer.rs) |

普通 Release 日常使用须可操作、可取消返回，无持续卡死、崩溃、数据破坏或影响任务完成的资源耗尽。精确帧预算、长期增长归因和压力专项后移；实际证据见[验证索引](validation/README.md)，不按测试数量或平均 FPS 宣称通过。

## 下载提交与恢复

正文来源、目录由 Rust 签发和复核。各变体／格式分别校验能力、字节、尺寸、完整解码及适用源摘要；本地 SHA 只证明本地一致性，不冒充远端摘要。

文件用本任务独占临时路径、有界流式写盘、文件同步和不覆盖提交，目录身份前后复核。提交后同步或回执失败保留目标并报告未知；不能退化为覆盖 rename。取消只清理本任务有归属的临时文件，提交开始后不承诺目标不存在。清理已确认下载历史不删除图片或改 ID 高水位。

任务先持久化，重启暂停传输并明确核验绑定文件；确认缺失且重新取得当前图片能力与目录授权后才可明确重试。新任务保留旧历史，不恢复历史 URL、Range 或自动重发。目录选择／记忆复用原生许可与身份校验，失效或迟到结果不覆盖新选择；收藏导出目录授权独立。

启动先锁定实例与业务根，再预检库／旁文件并迁移。损坏或恢复选择失效时保留原件、走受控恢复入口；副本审阅／选择绑定身份和指纹，切换在下次完整启动应用，不在线替换活动库。恢复副本撤销会话、未决授权和外部目录许可；未纳入快照的文件明确另行备份。详见[升级恢复](UPGRADE_RECOVERY.md)和[快照证据](validation/database-snapshots-2026-10-13.md)。

## 当前交付与后续平台

当前正式交付为 1.0.2 Linux x86_64 本机个人 AppImage，`bundle.active=true`、目标 `appimage`。使用项目隔离 Ubuntu 22.04 构建基线和 GTK 3.24.52（关闭 Tracker），最低 GLIBC 2.35／GLIBCXX 3.4.30；Ubuntu Xvfb 和 KDE Wayland/FUSE、X11/免 FUSE 启动有本版证据，不外推其他平台。原生普通 Release 与 [run-trial.sh](../scripts/run-trial.sh) 保留。AppImage 使用系统用户数据目录，仓库试用仍隔离在 `.tools/trial-data`，不会自动迁移或覆盖。主窗口按主屏幕比例、约一半屏幕面积初始化，使用逻辑尺寸适配高 DPI。

普通、account-write受控和smoke-test构建分清。普通命令已提供当前图片显式审阅／确认，不读取受控环境变量；account-write继续限定专用启动器及单图范围，smoke只在诊断构建存在。受控丢回执开关只在account-write编译：成功评分3后匹配指定图片原子单次丢回执，恢复0不受影响；普通恢复进程不携带受控变量，固定校验程序身份并与受控窗口共用独立数据锁。普通详情和账号“按图片ID查看”复用既有单图读取与Viewer，实际发送共用账号／持久协调器；不绕过受控启动器／普通打包保护。构建、浏览器合成、原生可见、实体输入、真实账号和跨平台分别记录证据。

正式 1.0.2 已交付，后续按反馈提供普通试用程序，附启动方法、已知限制、数据位置及回退说明；验证范围按 [README](DEVELOPMENT.md#按改动运行检查) 选择，当前待验证事项见 [TODO](../TODO.md)。

Konachan、GNOME、macOS ARM64、壁纸及其他后移项仍按明确需求推进。Linux 安全存储已接入 Secret Service，真实账号与钱包边界仍待验；GTK 使用隔离构建且关闭 Tracker。跨发行版、远端 CI、签名公证与公开发布未执行不宣称通过。包身份与当前选择分别由 [manifest](releases/manifest.json) 和 [STATUS](../STATUS.md)维护。

## 1.0.2 登录与浏览恢复

`login_persistence.rs` 编排 `AccountReader` 与固定的 Secret Service 助手：凭据仅经 stdin/stdout 管道传输并在内存中清零，不经过日志、普通配置或数据库；进程执行位于阻塞工作线程，有 30 秒边界。非敏感账号 ID 标记控制自动登录，退出、取消或切换先撤销标记；启动重新认证、核对稳定账号 ID 后才恢复镜像许可。失败不降级明文保存，取消先撤销原有请求，再按登录代次处理迟到存储。

`resources/navigation.rs` 保存至多 24 份、每份至多 240 张公开列表元数据；前端返回／前进各保留至多 10 步的查询、分页与网格位置。快照不持有图片租约或账号预览许可；恢复创建新代次和新 token，旧租约继续失效。高清正文仍由既有资源预算控制。

投稿者使用 `SearchSpec.uploader`、`providers/uploader.rs` 与现有列表命令，UI 不拼接 HTTP 查询。公开资料的名称与 ID 完全匹配；投稿列表沿用匿名图片链、分级及下载校验。

## 详情高清复用与首次下载目录

Resources 复用已有有界 LRU 容器，独立缓存已经完整校验的高清压缩正文，不进入缩略图磁盘缓存。缓存键包含可信 URL 与图片／变体／格式／声明元数据；命中前仍验证当前租约，清缓存撤销旧许可并释放两类内存缓存。WebKit 展示仍需解码，不跨进程持久化高清正文。

保存命令在提交任务前检查下载目录是否已确认；未确认时复用原生目录选择和既有目录许可链。取消选择明确返回未开始下载，任务未持久创建；显式应用目录、已选择的有效目录以及成功恢复的持久许可可复用。重启不记住的选择不自动授权。
