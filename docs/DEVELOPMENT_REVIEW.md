# 维护结论

当前交付、源码清理与未验边界统一见[STATUS](../STATUS.md)，剩余工作见[TODO](../TODO.md#当前待办)。以下为按日期保留的审查记录，其中“当前”“未提交”“未开放”和旧包保留等表述只对应当时程序；不覆盖后续1.0.4私有发布、兼容退役及旧二进制清理结果，不作为平行待办。

## 2026-11-05 Rust网页／Tauri退役与1.0.4普通交付

用户将故障恢复专项后移至正式使用反馈后，已删除Rust非API网页协调／DOM解析、旧Tauri外壳及专属依赖／smoke入口；保留Session授权窗口、固定本站退出清理、钱包、资源／下载、数据兼容和旧包。版本统一1.0.4，普通Release f25043be与随包目录已生成；完整离线、严格Clippy、实际worker、随包校验及临时库往返通过。新产物GUI／资源采样受桌面／沙箱条件限制，未冒记通过，详见[本轮证据](validation/desktop-api-runtime-retirement-2026-11-05.json)。以下较早章节保留当时事实。

## 2026-11-05 旧原生进程与Rust原生网页分支退役

独立native Broker、原生宿主／DOM脚本、Scratch／CancelSlot、原生账号代次与登录／读页／写回、专属probe与测试已删除。共用browser_role只保留当前窗口／Session安全，旧原生诊断组不再进入完整检查；新debug244项实际桌面、受控合成2项及完整Rust／前端／工具回归通过。新Release worker5e2e9c0b的K账号进入、只读浏览及退出／重连已获用户确认，其余故障／写入／随包GUI不外推，详见[本轮记录](validation/konachan-native-host-retirement-2026-11-05.json)。

仍待退出的是Rust desktop非API HTML协调、webpage_account／identity等DOM解析契约及Tauri外壳／依赖；冻结旧包不改。下列较早“原生宿主仍引用DOM函数”的判断保留其当时范围，不再作为当前调用结论。

## 2026-11-05 删除统一宿主DOM执行器

已核对统一WebpageRoles的普通main／API诊断调用，业务DOM导航、快照／控件、轮询与HTML排队无日常调用，现已删除而非保留禁用分支。read只接受固定本站清理；共享权限、Session、验证窗口和撤权清理保留。相关DOM专属用例随退役删除，共用安全回归改在当前API／清理入口执行；完整离线与实际worker244项（0跳过）通过。会话模块e2a3312a的K明确退出／重连及读取GUI已获用户确认，故障和独立随包GUI边界保留，见[本轮记录](validation/desktop-dom-executor-retirement-2026-11-05.json)。

旧原生宿主仍引用browser_role的DOM函数，Rust非API账号协调／解析和legacy-tauri仍在；validRequest仍用于识别有界旧帧并拒绝执行。因此不能删除共用browser_role、全部DOM脚本或Tauri依赖，也不将本轮称为全量兼容退出。

## 2026-11-05 普通宿主退出业务DOM

普通main.cjs硬编码isolatedApi后仍传入DOM提取脚本，且原通用read对K业务网页没有最终拒绝。本轮移除普通脚本加载和随包文件要求，主进程与WebpageRoles共用有界固定清理校验；isolatedApi的read在创建角色／排队前拒绝业务请求，navigate也拒绝内部误调用。双站API业务及原会话／窗口安全策略保持共用，旧非API分支暂留仓库；不以本次脚本缺席声称整个DOM／Tauri兼容已删除。

完整离线20组、实际默认worker273项（0跳过）及实际随包边界核对通过；源码新宿主K账号进入、搜索／翻页与详情评分刷新已获用户确认；退出清理、故障及随包GUI仍待验，详见[退役证据](validation/desktop-api-only-host-2026-11-05.json)。下列此前清单保留当时范围，普通API写回正常单图及取消审阅的最新反馈见STATUS。

## 2026-11-05 工作树与文档收尾

当前普通API入口已接K凭据登录、收藏与个人评分读取；系统钱包记住登录、正常重开后同Session API重认证并核对稳定ID，以及退出后不恢复已获用户确认。普通API写回仍未开放，受控单图0→3→0已通过并恢复；1／2分首轮失败后已只读确认远端0并暂停原队列；修复生产范围检查后，第2轮0→1→2→0三步权威confirmed且已恢复0，新试验库未决0，普通GUI仍未完成。高级查询已有七项Safe有限部署样本。冻结Release与后续debug源码分开标识；下方带日期的审查保留当时事实，不能覆盖当前状态。

只读核对346个已删除的src-tauri路径，在backend下均有同相对路径文件，迁移文件未被Git忽略。核对时共有493个未跟踪文件，其中backend367个、desktop18个；这表示尚未暂存／提交，不表示迁移丢失。backend／desktop路径检查未发现.env、数据库、日志或私钥后缀文件，不据此宣称完成内容级秘密审计。提交时应成组核对旧路径删除、新路径新增及脚本／配置引用，不以删除统计判定源码损失；本轮未暂存、提交或推送。

源码快照工具原已收录backend、desktop与脚本等路径，但漏收顶层ROADMAP.md，本轮补齐。使用既有工具保存并严格核验本轮检查点，位置见维护日志；源码快照不包含业务数据或浏览器profile，不替代业务备份、运行验收或Git提交。

## 无需人工协助的审查收尾（2026-11-04）

本轮核对当前源码的API／网页分派、Session与frame校验、撤权／取消／迟到结果、流清理额度、固定路由、错误分类和资源复用，未确认新的代码缺陷。既有关闭、背压、分级校验与构建解耦修复继续保留；不因审查而重写业务。账号调查与定向复验见[收尾证据](validation/desktop-independent-review-2026-11-04.json)，后续依赖只在[TODO](../TODO.md#当前待办)维护。

### 兼容退出清单

截至本轮1.0.4普通Release，当前生产链仅保留以下入口；旧候选与历史源码检查点独立保存。

| 范围 | 当前结论 |
| --- | --- |
| `desktop.rs`／`desktop/webpages.rs` | K只走固定Session API，旧网页连接／重核／浏览器ID恢复及DOM读取／写回删除；沿用的webpage命名仅表示原协调接口，不含网页业务传输 |
| Providers | 保留Y Rust API与K Session API及严格元数据／账号核验；HTML／DOM解析器和专属测试删除 |
| `desktop/webpages.cjs`／`browser_role.cjs` | 保留受限窗口／Session安全、API／JPEG与固定退出清理；父端只接受带代次的固定本站清理帧，不接受旧业务网页帧 |
| Tauri／WebKit／GTK／DOM依赖 | Rust外壳、命令注册、legacy-tauri／smoke-test／custom-protocol与前端Tauri桥接／API／CLI删除；默认及全特性Cargo闭包无这些依赖。Electron自身桌面动态库依赖另列 |
| 数据与回退 | 旧持久枚举、数据库迁移、业务协调器、旧包及历史证据保留；不自动搬数据或转换凭据，不恢复旧写入许可 |

## 工作树复核与证据边界

2026-11-04，基于未提交工作树。下列发现用于安排后续开发，执行顺序和验收条件见[当前待办](../TODO.md#当前待办)。

| 证据类型 | 观察及适用范围 |
| --- | --- |
| 临时目录复现 | 在随包布局中保留 `desktop/session-policy.cjs`，从清单中省略该条目，[loadLayout](../desktop/layout.cjs) 仍接受该目录。复现范围是清单完整性校验，未观察到日常候选实际缺文件 |
| 源码审查 | [下载面板](../src/lib/Downloads.svelte) 将活动读取失败转为空数组，可能开放历史清理审阅按钮；[下载管理器](../backend/src/downloads/manager/history.rs) 仍复核活动任务。尚无误删记录 |
| 调用链审查 | [worker](../backend/src/desktop.rs) 的启动、派发和关闭仍调用 Tauri 异步运行时，[Cargo 清单](../backend/Cargo.toml) 仍要求 Tauri 构建依赖。K 网页业务另有生产调用，两项退役的前置条件不同 |
| 性能待测 | [布局检查](../desktop/layout.cjs) 在建窗前同步计算摘要；下载面板挂载时按秒尝试读取任务页、活动与恢复状态。已定位测量位置，尚无当前候选的耗时或优化收益数据 |

该次审查运行了桌面交付和 Session 两组定向测试，均通过。没有新增普通 GUI、目标站契约或完整构建证据。

## 2026-11-04 当前交付与文档审视

结论：Y已有可日常试用的API普通候选；双站完成仍受K同Session API挑战、K后续业务／安全登录闭环及共享兼容退役限制。当前优先补同一Y候选的原生轨迹与恢复／短时资源证据，不先重写框架或重复出包。执行项只在[TODO](../TODO.md#当前待办)维护。

| 发现 | 依据与处理 |
| --- | --- |
| 当前状态被历史过程淹没，已完成项反复回到待办 | 原STATUS并列多代候选，TODO的A1–A6混合实现经过、已验与待验。当前状态改为能力／证据边界，TODO只留下一步、依赖和完成条件；全文归档，不改写原始验证 |
| 入口文档互相冲突 | README／开发指南仍称Y账号或记住登录未验，AGENTS称候选依赖宿主Electron；与[收尾记录](validation/desktop-yandere-daily-closeout-2026-11-04.json)不一致。修正Y已接受范围，区分源码启动器与随包候选 |
| 开发指南优先引导旧外壳，逐轮接线报告挤占运行方法 | 原本机入口先给Tauri命令，随后大量D1–D6网页细节。改为Electron debug→真实worker管道→按需普通候选；旧命令仅作兼容重现，协议和职责引用架构 |
| 共享网页／Tauri代码暂不能整体删除 | `desktop/session-api.cjs`实际调用选中Session的fetch；Y固定API测试在`backend/src/providers.rs`，K仍有网页生产路径，worker仍依赖Tauri。按能力与恢复退出条件逐项删，不把目录更名或主界面统一算依赖退役 |
| 未提交迁移范围很大 | `codex/1.0.4`已有backend／desktop新增及src-tauri删除等大量工作区变更。保留现有成果与[源码检查点](validation/desktop-yandere-daily-closeout-2026-11-04.json)，后续具备提交授权时按可构建依赖边界整理；本轮不暂存、提交或改代码 |

本次为本地文档／状态与关键源码入口复核，不是逐行代码安全审计；未新增源站请求、账号写入、应用测试或构建。既有测试数字只属于原记录。文档维护以唯一事实归属、按改动检查、条件未变不重复探测为准；详细方法见[开发指南](DEVELOPMENT.md#文档更新与事实归属)。

## 2026-11-03 API回归架构审视

本次范围为全项目模块／调用链与规范审视，非逐行安全审计；只改文档，没有运行程序、基准或真实账号测试。工作区已有大量未提交代码／文档与backend、desktop迁移，均保留。本轮结论与依据：

| 发现 | 代码／已有证据 | 影响与处理决定 |
| --- | --- | --- |
| P1 当前业务仍受单网页串行导航约束 | desktop/webpages.cjs的role.tail、navigate、loadURL及executeJavaScriptInIsolatedWorld；desktop.rs的read_webpage_chunk，worker.cjs的webpage_read | 不是把一个URL改为.json即可完成迁移；替换传输、账号许可与协议，并删除生产DOM调用链 |
| P1 收藏读取有重复导航成本 | 已有[耗时记录](validation/desktop-collection-speed-2026-11-03.json)：48项导航12→10，用户仍反馈超过1分钟 | API批量元数据与有界并发替代页面读取；保留稳定身份／分页一致性，不为速度删除核验。未实测新API，不能归因所有图片耗时或承诺倍率 |
| P1 新旧账号许可不能直接互换 | providers/account_read/continuation.rs对网页／API会话作区分；现有API认证、镜像与队列仍在 | 同Session API须有独立契约和身份验证，复用协调器而非绕过webpage_only或给旧网页身份强加API许可 |
| P1 现行规范要求退役API，与最新目标冲突 | AGENTS、ROADMAP、TODO、ARCHITECTURE及源站／会话方案 | 本次统一替换为API目标；旧D任务与详细架构归档，既有验证事实不篡改 |
| P2 图片链与业务网页链应分开评估 | Resources／Downloads／Storage仍复用Rust，yandere.rs保留post.json编码 | 保留缓存、解码、下载事务与本地数据；K媒体按变体单验，必要时同Session有界流，不另建下载系统 |
| P2 API复用可减少重写但并非整体回滚 | 原API Provider、账号读取／写回、SearchSpec仍存在；统一Electron UI及worker已接通 | 恢复API能力而非回滚整个Git树，不恢复Tauri外壳、不覆盖用户数据；按功能验收逐项删除网页专属代码 |

新API仍需部署契约、K同Session通行／身份、真实写回、GUI与性能证据；这些缺口只在[TODO](../TODO.md#当前待办)跟踪。下方旧日期审查保留历史上下文，其中网页优先、API退役、D1–D6排期均不再有效；功能矩阵已按当前API目标更新。

当前正式基线为1.0.3 AppImage，`codex/1.0.4`工作区含未提交的Konachan功能与yande.re评分优化。已交付能力、候选身份及限制见[STATUS](../STATUS.md)；本轮审查以实际工作树为准，不以冻结程序代替源码。

继续沿现有调用链定向修复，保留账号隔离、未知写入先核验、有界资源与恢复保护；不因文件体积启动无关拆分。运行与改动匹配的检查，具体见[开发指南](DEVELOPMENT.md#按改动运行检查)。

历史审查见[原文](history/2026-10-26/DEVELOPMENT_REVIEW-2026-10-13.md.txt)，当前与目标架构见[架构说明](ARCHITECTURE.md)。下方10月审查保留当时结论，其中“保留Tauri”和平台安排已被2026-11-02决定覆盖。

## 2026-11-03 统一交付与兼容代码复核

同日评分提交迁移已将旧K固定星级控件校验提取到共用`browser_role`，统一双站确认走原AccountReader审阅和持久同步协调器；未评分控件证明、一次点击与权威读回见[本轮证据](validation/desktop-vote-submit-2026-11-03.json)。新框架真实部署／GUI与恢复验收仍缺，因此保留旧传输和候选，不提前退役。

统一入口已有同一Svelte界面、双站隔离网页角色及Rust业务复用。此次收敛了JS／Rust两份网页超时分类：`desktop/protocol.json`为共同预算源，补齐评分读取、镜像／同步核验和审阅的长等待。构建以输入及产物摘要绑定整套入口，运行中worker另核对实际映像；CI在默认配置worker构建后显式跑真实管道，避免无二进制时全部跳过。debug／普通Release分别构建，独立交付复用现有Electron档案校验与许可／源码归档，不新增浏览器或下载业务实现。

| 保留代码 | 当前调用与保留理由 | 退役边界 |
| --- | --- | --- |
| `backend/src/lib.rs`的Tauri注册、前端`desktop.ts`旧桥接及Tauri依赖 | 旧正式版／冻结候选和未替代的登录、评分写回仍需恢复；新worker也还使用`tauri::async_runtime` | 对应功能与恢复替代验收，生产无调用后移除；此次不提前删除 |
| yande.re API／密码登录、旧热门与公开资料Provider | 新入口不调用，但原功能未全部由网页替代；旧Recent／Calendar与UTC排行语义不同 | 保留等价功能／旧查询兼容与账号恢复，不通过自动改查询或API兜底掩盖缺口 |
| 独立K `electron_host.cjs`／native Broker | 旧候选的网页读写仍调用；通用窗口边界和DOM提取已经与新入口共用 | 新宿主完成其写回及恢复验收后删除专属进程与传输，不复制第二套双站状态机 |
| 旧AppImage／GTK及许可工具 | 保留1.0.3重现、回退和补丁证据；当前worker仍有本机动态库依赖 | 新交付明确替代且必要回归无依赖后才删；独立候选不冒用Ubuntu基线证据 |

旧热门查询保留明确另开UTC排行的操作，原规则／书签／默认主页不变。后续已补yande.re旧热门四周期及双站公开投稿者ID网页实现，并提供本次运行内的官网登录只读重核；目标部署仍待验，未把上游结构当作实测证据。源码新增检查见[兼容与恢复记录](validation/desktop-compatibility-2026-11-03.json)，上一交付身份见[交付记录](validation/desktop-delivery-2026-11-03.json)。剩余开发及暂挂手动验证只在TODO维护。历史审查以下保留当时事实。

## 2026-11-02 项目审查与迁移结论

**采用Electron统一主界面与双站网页访问，保留已有Rust业务和Svelte界面。** 当前共享基础足够支持渐进迁移；主要工作是拆开桌面运行时依赖、统一网页访问和会话持久化、补齐新网页契约，并在替代验收后删除旧链路。无需重写数据库、图片／下载或同步框架。

本轮沿前端入口、命令、查询／站点适配、账号、图片、下载、存储／恢复、桌面边界、测试／CI和打包材料做结构性审查，核对当前差异与既有验证记录；不是全仓逐行安全审计。本轮不执行代码修改、应用测试、构建、源站登录／写入或数据迁移，旧测试数字仍只属于对应批次。

### 影响后续开发的发现

| 发现 | 当前源码／证据 | 处理结论 |
| --- | --- | --- |
| 桌面依赖分散，换入口不能完成迁移 | [lib.rs](../backend/src/lib.rs)含命令／状态／事件／资源协议／启动恢复；[platform.rs](../backend/src/platform.rs)选择器依赖Tauri窗口与GTK；资源、下载、恢复和网页宿主仍调用`tauri::async_runtime`。多个Svelte组件直接导入Tauri API | 提取薄桌面桥接和Rust运行时边界，先接一条真实功能闭环；目录许可与文件事务保留Rust权威。前端先收拢已有invoke／事件／资源URL调用，不重新编排业务 |
| 业务共享基础已存在 | [sites.rs](../backend/src/sites.rs)、Core／SearchSpec、Resources注册／许可、Storage、Downloads、AccountReader按站状态、AccountCollections和前端account-session／download-actions | 继续复用。同类站点动作不能另建镜像、队列、缓存或下载器；不把10月审查中已修复的单会话问题再次列为当前缺陷 |
| 网页宿主仍是K专用 | [electron_host.cjs](../backend/src/site_access/electron_host.cjs)固定域名／路由／星级DOM；[native.rs](../backend/src/providers/konachan/native.rs)拥有单一Broker／导航槽位；[webpage_snapshot.js](../backend/src/site_access/webpage_snapshot.js)是既有提取入口 | 一套宿主实现、按站会话实例和导航队列；站点声明拥有域名、路由、DOM与评分契约。共用逻辑不等于共用Cookie、账号许可或一把跨站长时间导航锁 |
| 查询存在重复，差异也真实存在 | [yandere.rs](../backend/src/providers/yandere.rs)与[konachan.rs](../backend/src/providers/konachan.rs)重复日期／分级／几何／排序词编码；分页、随机与路径约束并不相同 | 迁网页时提取已有重复的纯编码／校验，保留部署差异和独立样本；不简单改域名，也不为两个站点引入动态插件框架 |
| yande.re网页化超出列表替换 | [providers.rs](../backend/src/providers.rs)及tags／lookup／uploader／popular／identity／collection_check仍有业务API或API专用约束，旧Recent／Calendar保存查询依赖旧语义 | 逐功能迁移搜索、详情、标签、投稿者、历史热门、账号与读写；API证据只作语义对照。旧查询需等价网页映射或显式待处理状态，不静默改含义；无等价路径就保留缺口并作范围决定 |
| 登录持久化尚不满足新目标 | K使用随机非持久分区和临时profile；[login_persistence.rs](../backend/src/login_persistence.rs)是yande.re钱包密码＋启动重新认证，不能直接当浏览器会话恢复 | 尽早独立验收网页登录→关闭应用→重开。稳定profile、站点记住登录行为、存储保护、退出清理及身份复核共同决定可行性；只加`persist:`不能宣称完成 |
| 功能接通不等于完整可用 | [功能与账号记录](validation/konachan-features-account-2026-11-02.json)证明K有限只读／Sample／指定单图3→2→3恢复，仍缺普通GUI队列等；JPEG明确遭挑战 | 继承有限证据，继续完成对应普通功能。K媒体受限作为独立交付缺口，不能靠扩大图片预算、Cookie迁移或重复请求解决；新传输方案需定向证据 |
| 包与验证仍绑定旧架构 | npm／Cargo仍声明1.0.3和Tauri；[CI](../.github/workflows/check.yml)含Ubuntu与macOS编译；[打包工具](../scripts/appimage/README.md)已准备K专属Electron43.8.6随包，尚非统一外壳交付 | 保留可复用的校验、隔离构建和许可材料，最终随新入口调整。当前平台目标删除不等于本轮删CI。旧GTK专属补丁／工具只有确认生产与必要测试均无依赖后才退役 |

### 双站功能基线与迁移缺口

本表按当前API路线维护功能范围，不另维护任务状态；后续执行与完成条件只在TODO。实现与证据以STATUS为准，K各候选能力不能混用。

| 功能组 | 当前基线 | 继续保持的范围 |
| --- | --- | --- |
| 浏览／搜索／补全 | 双站API已接；K基础读取和有限高级查询已有部署／旧候选GUI证据 | 结构化查询、取消／分页、标签类型、同ID跨站隔离；新增反馈按实际场景处理 |
| 筛选／排序／排行／投稿者 | 既有SearchSpec与UI复用；K七项高级查询Safe有限样本、公开投稿者API已有证据 | 全部原筛选与已支持排序、UTC排行及旧查询兼容，不外推未验组合 |
| 详情／图片／下载 | 共用资源／下载；K有限JPEG／原图及Y既有下载／重开已有反馈 | 查看、分级、可信媒体许可、目录／进度／取消／核验／明确重试；未覆盖变体保留限制 |
| 本地数据与桌面体验 | 原图库、历史、书签主页、导入导出、设置、缓存、快照恢复保留 | 保留数据模型与实际桌面交互；本轮临时库往返已验，新产物GUI未验 |
| 登录与重启 | 双站钱包／内存模式与稳定ID核对已接，正常重开／退出已有各自候选反馈 | 不导出Cookie、不恢复旧许可；故障GUI按用户决定后移 |
| 收藏／个人评分 | 双站API复用镜像与持久队列；指定单图真实正常往返有证据 | 普通审阅／确认、未知先只读核验、同图串行和账号隔离；不扩大真实写入授权 |

### 复用与退役判据

- 共用一套生命周期、取消／代次、账号镜像／队列、图片许可／缓存、下载、存储和UI动作；按站保留数据与运行状态。查询或API字段先以两站证据确认相同，再提取公共部分；差异不强行合并成宽松解析器。
- 现有API作为目标能力复用；网页业务、Tauri桥接与独立K宿主仅作过渡。每项记录替代入口和退出条件，完成新路径功能／恢复验证且无生产调用后删除专属代码、依赖、测试与文案；协议／数据兼容读取及历史证据不按“旧”一并删除。
- “不做无关重构”不阻止本次目标必需的运行时解耦和重复消除；同样不授权全仓改名搬目录、业务重写或通用框架建设。迁移中的`backend`目录名暂不作为单独改造任务。

### 官方依据及证据限制

Electron采用多进程模型，本地界面与远端页面需要隔离权限；主进程管理窗口和有限桥接，Rust保留业务所有权是本项目的设计决定，非官方规定。[进程模型](https://www.electronjs.org/docs/latest/tutorial/process-model)、[安全建议](https://www.electronjs.org/docs/latest/tutorial/security)支持上述隔离边界。

`persist:`分区提供持久会话，但会话Cookie与持久Cookie仍不同；网站过期／撤销也不由分区控制。Linux的safeStorage存在`basic_text`弱后端，不能据API可调用就宣称安全；其文档也不证明整个浏览器profile均被加密。详见[Session](https://www.electronjs.org/docs/latest/api/session)、[Cookies](https://www.electronjs.org/docs/latest/api/cookies)、[safeStorage](https://www.electronjs.org/docs/latest/api/safe-storage)。

本轮核查的是官方当前文档；固定43.8.6原文地址未成功取得，实施时须对最终锁定运行时的API与实际Linux存储行为复核，不把latest文档的新接口当作43.8.6已提供。本轮没有访问账号内容或证明双站持久会话可用，具体实验与验收在TODO的D3。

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
| R1／高：账号上层仍为单会话 | [AccountReader](../backend/src/providers/account_read.rs) 的 ReaderState 只有一份 active、pending、revision、scan 和 review；supported 拒绝 Konachan，recover_abandoned／status_locked 等路径固定使用 Yandere。相对地，[AccountCollections](../backend/src/accounts.rs) 与 [AuthSessions](../backend/src/auth.rs) 已有按站隔离槽位 | 仅解除 supported 限制，无法得到两站独立登录／取消／恢复。建议在现有 AccountReader 内按 Site 持有独立站点运行状态，保留底层账号协调器；认证／读取／评分传输交给站点适配。先覆盖 A 站登录过程中 B 站登录、A 站退出不影响 B 站、迟到回执与各站队列恢复。两个固定站点不要求动态插件注册或重建通用会话框架 |
| R2／高：持久登录同时耦合站点和操作系统 | [login_persistence.rs](../backend/src/login_persistence.rs) 的 helper／secret 固定 secret-tool 和 yandere 条目属性，只有一个 remember-login.enabled；[CheckInput::from_saved](../backend/src/providers/identity.rs) 也固定构造 Yandere | Konachan 和 macOS 都会碰到此处。分离“自动登录策略／代次／标记管理”与“平台安全存储后端”；持久记录带格式版本和站点，钱包条目显式命名作用域，恢复后继续核对稳定远端 ID。兼容读取既有 yande.re 条目，不把旧标记误解释为新站点。不要求同站多账号同时在线；不提供明文回退 |
| R3／高：站点能力散落，尚非完整适配边界 | [query.rs](../backend/src/core/query.rs) 的 validate_list_capability／api_only 含站点部署限制；[providers.rs](../backend/src/providers.rs) 编码 Moebooru 查询并限制预览域，[sample.rs](../backend/src/providers/sample.rs) 限制图片路径／变体；tags、lookup、账号各自再判站点。[disk.rs](../backend/src/resources/disk.rs) 的 valid_url 只按 Yandere 校验预览；[download-state.ts](../src/lib/download-state.ts) 的预算／重试也限制 yandere | 增加一个站点会同时改 Core、Provider、Resources、UI，容易出现“列表可读、图片不可读、重试被拒绝”的半开放状态。将通用 SearchSpec 输入合法性保留在 Core；部署能力、查询编码、解析及可信 CDN 规则由站点适配拥有。后端输出可序列化的能力说明，UI 据此展示；Rust 仍重新校验每次请求。缓存接受 Rust 已核验的资源描述与结构化键，不自行选择 Yandere 校验器；不得简单把 CDN 放宽为任意 URL |
| R4／高：平台边界超过 platform.rs 的范围 | [platform.rs](../backend/src/platform.rs) 的目录选择仅 Linux；[DirectoryGrant](../backend/src/downloads/directory.rs) 的 access／identity 在非 Linux 拒绝，并使用 /proc/self/fd 锚定目录；[DirectoryIdentity](../backend/src/storage/download_directory.rs) 持久化 device／inode；磁盘缓存借用 Downloads 的 DirectoryGrant。恢复选择与子进程启动另散布在 lib.rs 和 [profiles.rs](../backend/src/storage/snapshots/profiles.rs) | macOS 不是只补目录对话框就能交付。把经过验证的目录句柄／身份核验／不覆盖提交收拢到平台文件模块，下载、缓存、导出通过该模块操作；保留 Linux 现有安全性质。将数据／缓存根目录解析与业务恢复流程解耦，XDG／AppImage 子进程逻辑留在 Linux 启动实现。新增平台应独立核验目录替换、权限撤销、文件已存在、崩溃残留，不用普通字符串路径代替许可 |
| R5／中：Commands 知道资源内部结构 | [read_list_posts](../backend/src/lib.rs) 在获取列表后直接锁 Resources.entries，维护 posts／samples／jpegs／originals 多张表并签发 token；[Resources](../backend/src/resources.rs) 暴露 client、generation、entries 等内部对象。导航／收藏／保存图片入口也依赖同一资源所有者 | 新列表来源或新变体需要调用者重复维护多表和锁顺序。优先增加 Resources 内部的“注册已校验列表／单图”操作，把状态更新及许可一致性收回资源层，Commands 只编排。随后按业务域移动命令／启动／诊断代码。lib.rs 当前 5503 行包含大量测试特性代码，行数本身不构成重构理由；直接访问内部不变式才是调整依据 |
| R6／中：UI 的可复用组件多于可复用动作 | [App.svelte](../src/App.svelte) 同时维护查询、分页、导航快照、设置保存和弹层；[AccountLogin](../src/lib/AccountLogin.svelte) 与 [AccountRead](../src/lib/AccountRead.svelte) 各自编排登录／退出／状态刷新；[ViewerAccountScore](../src/lib/ViewerAccountScore.svelte) 也维护账号读取及代次。投稿者 [IPC](../backend/src/lib.rs) 只收 name，[Provider](../backend/src/providers/uploader.rs) 固定 yande.re/user.json | 新增站点时 UI 条件与取消顺序容易各自演进。把浏览会话、账号会话、下载动作的现有流程逐步移到小型业务控制模块，组件继续管理布局／焦点／输入；优先抽取重复动作，不先拆所有页面。投稿者请求补 Site 作用域，迟到结果匹配站点与名称。Rust 继续是业务权威，前端控制模块不复制同步状态机 |
| R7／中：DTO 与能力语义易漂移 | [contracts.ts](../src/lib/contracts.ts) 手写对应 Rust DTO；ImageVariant 的 downloadAvailable 同时被 [viewer.ts](../src/lib/viewer.ts) 用于判断可查看性，查看／下载预算分别在 TS、Provider、Resources 中表达；[core/image.rs](../backend/src/core/image.rs) 也包含源站 RawImageMetadata 解析字段 | 增加站点／格式时，“存在该变体、已验证可下载、平台可显示”需要明确区分。保留现有公共字段兼容，在实际扩展时增加明确的查看／下载能力及不可用原因，预算由 Rust 权威判定，UI 用同一结果解释。先用 Rust 序列化样本与 TS 校验交叉测试主要 DTO／错误回执，再根据维护成本决定是否引入类型生成；不为了本次评审新增依赖。RawImageMetadata 更适合随 Provider 解析迁移，Core 保留规范化模型 |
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
