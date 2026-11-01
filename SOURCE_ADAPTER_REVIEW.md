# 源站能力与契约审视

## 当前采用的路径（2026-11-01 复审）

本节覆盖下方历史候选的现行状态描述，保留旧证据原貌。在线官方资料核查、方案比较及适用限制集中见[会话方案](docs/history/2026-11-01/KONACHAN_SESSION_PLAN.before-cleanup.md#路线复审2026-11-01)；新增搜索实现与目标部署读取边界以[状态](STATUS.md)及对应验证记录为准。

| 能力 | yande.re 正式 1.0.3 | Konachan 工作区候选 |
| --- | --- | --- |
| 列表与基础标签 | 既有 API 优先／限定 HTML 回退 | 新候选使用无调试模式Electron原生网页角色导航`.com/post`，固定隔离世界脚本提取DOM；最多两个字面包含／排除标签，分级与分页受Rust校验 |
| 详情与历史重开 | 既有 Post／资源链路 | 复用 Post 与固定 ID 网页查询；120d586b详情点标签已获用户确认正常 |
| 预览与缓存 | Rust HTTP／Resources | 匿名 Rust 预览链路，不携带浏览器 Cookie；保留已有历史与缓存 |
| 高级查询／排行 | 以既有逐项证据为准 | 开发候选接通尺寸／比例／分数／日期／投稿者和时段评分排行，真实网页仍待验；日常120d586b未改变 |
| 补全／随机／高清 | 以既有逐项证据为准 | 未开放，不从 Moebooru 或另一站推定 |
| 账号／收藏／评分 | 既有身份、持久队列和恢复边界 | 未开放，访问通行不授予账号许可 |
| 平台与交付 | Linux AppImage，具体范围见 STATUS | 普通 Linux 候选，仅本机 KDE／X11 有成功反馈；实际 AppImage 及其他平台待验 |

Konachan 不执行 API 与网页自动互切；正常空页、挑战、结构变化、网络错误分别处理。网页主页面网络不受 DOM 快照 2 MiB 上限保护。历史官方API帮助读取仅是文档证据，不是本机 API 恢复可用的证据。

日期和投稿者候选采用本站[搜索帮助](https://konachan.com/help/cheatsheet)中`date:`、`user:`及`order:score`语法。时段排行使用现有UTC日历范围与分数降序，按结构化`created_at`检查半开区间，缺日期、越界和错序拒绝；这是实现约束，尚非目标部署时区或完整结果的实测结论。投稿者仅作投稿列表筛选，未开放本站公开账号资料、登录或身份能力；不能调用yande.re资料API替代。

## 2026-11-01 无调试模式原生宿主（当前）

当前只保留120d586b验证方案：已有Electron43原生`executeJavaScriptInIsolatedWorld`读取同会话官网DOM，不使用CDP、扩展、preload或UA修改。初始隐藏、验证时显示、成功后收起；图库搜索／翻页／详情标签、取消后重试和停留后继续获用户确认。旧WebKit／调试管道实现与专属依赖已从工作源码移除，宿主缺失时明确报错，不回退旧路线。运行时尚未随包分发；[验证记录](docs/validation/konachan-app-window-2026-11-01.json)、[当前方案](docs/KONACHAN_SESSION_PLAN.md)、[清理审查](docs/KONACHAN_CLEANUP_REVIEW.md)分别记录范围。

## 历史路线与证据

旧WebKit映射窗口、API／Cookie迁移、下载转换及CDP实验已停止作为工作源码路线。其结果、限制、官方引用和当时程序身份保留在[整理前审视](docs/history/2026-11-01/SOURCE_ADAPTER_REVIEW.before-konachan-priorities.md.txt)及[历史会话方案](docs/history/2026-11-01/KONACHAN_SESSION_PLAN.before-cleanup.md)，不回写为当前能力或恢复选项。后文带日期的yande.re报告亦保留当时证据范围；接入新能力先查本页开头的当前路径，再读相关样本。

## 2026-10-31 首版后星级扩展（实现与验证范围）

根据用户新增要求，工作区将普通评分从0↔3扩展为0／1／2／3：复用现有POST /post/vote.json、账号绑定与持久队列；个人评分1／2归为非收藏，3归为收藏；权威基准、发送前复核与提交后读回使用同一值域，缺映射仍通过原强化未评分证明才可归零。受控构建仍限定启动器目标及0／3目标值，不扩大真实测试授权。

此次已读取[Moebooru上游评分实现](https://raw.githubusercontent.com/moebooru/moebooru/master/app/models/post/vote_methods.rb)，该实现按配置范围保存正评分、0删除个人评分记录；上游不是目标部署证明。网页工具读取yande.re目标详情失败。此前部署已有评分2读取和0／3写回证据；本批尚无真实评分1／2写入、降分／恢复或当前站点星级样式证据。浏览器合成IPC的自动读取、1／2／3选择、未知回执只证明客户端行为，不能升级为真实契约验收。记录见[界面批次](docs/validation/ui-polish-2026-10-18.json)。


整理基线：2026-10-14；新增时段排行契约：2026-10-31；最近账号只读用户反馈：2026-10-24，正文／查看增量：2026-10-17。此文件是**当前实现采用的能力／语义与证据边界**，不是接口可用性的实时保证；矩阵内日期是各能力实际取证日期。任务清单见[TODO](TODO.md)，逐轮报告／JSON见[验证索引](docs/validation/README.md)，原研究全文见[历史快照](docs/history/README.md)。

接入能力时先定位下表已验证的站点／路径，再读对应部署样本与错误边界；未验证路径保持关闭。账号权威读取先于写回、正文与目录提交先于完整下载UI；具体生产开放前置只维护在[TODO待验证事项](TODO.md#当前待办)。网络条件未变时不重复探测，离线替身与上游文档不能升级为目标部署证据。

2026-10-29匿名组合补验：复用生产SearchSpec、URL与解析器，API／网页、All／Safe／Questionable／Explicit各两页，每页3条；16次HTTPS元数据请求均200，包含`thighhighs`／排除`monochrome`、宽1200–6000／高1000–6000、比例0.5–2.0（站点三位小数）、总分10–300与总分降序同时满足。未取图片、账号或写入。**同分排序不构成稳定分页快照**：Q网页及E的两路径第二页各有一个重复ID，其他跨路径同页ID也可不同。现有前端分页模型用实际ID重放后去重正确、保留继续翻页；不承诺完整排名或全量集合，不更改生产语法。方法、48次条目观测、逐页摘要与未通过的稳定分页检查见[组合证据](docs/validation/query-combinations-2026-10-29.json)。本批不扩为更广查询／自动故障回退／实体GUI验收。

2026-10-27下载回执保护变更后，匿名Safe #1271442 Sample（1061×1500、340904B）六阶段保存／重启／损坏／缺失／明确重试／再次重启通过，保留旧任务与目录、无第三任务、文件摘要及库完整性通过。[本批证据](docs/validation/saved-post-lifecycle-2026-10-19.json)。只复验既有API／CDN和8MiB范围，没有扩大源站契约、认证或写回能力。

2026-10-27更新证书／根证书／Tokio兼容安全依赖后，同生产Provider对Safe #1270237／#1262252元数据和Sample CDN均HTTP200、366779／347805B完整正文／尺寸／解码通过；独立原生Safe #1271463 Sample437664B六阶段下载／恢复／明确重试及文件／库审计通过。只复验既有匿名API／CDN与预算，无账号、写回、实体输入或新契约扩展；[修复范围](docs/validation/dependency-advisories-2026-10-16.md#2026-10-27公告刷新与兼容补丁)。

## 2026-10-26 单张Safe匿名账号缩略图链路复验

使用合成账号身份／单条本地镜像许可，主列表仍为离线，明确点击账号缩略图入口后由既有匿名按ID Provider读取1270237并请求真实CDN。原生WebView解码300×169，正文17816B、预览正文网络计数1；本地镜像保留合成800×600／总分10及个人评分3／收藏，公共posts、本地收藏、同步和下载均无新增。没有真实认证请求或源站写入，合成评分／收藏不是远端个人状态证据；只补新入口的匿名读取与正文呈现，不补完整集合、失效或未评分语义。

最终报告与隔离库审计见[账号缩略图追加](docs/validation/local-browsing-2026-10-19.json) `account_preview_live_2026_10_26`。首轮报告字段名与camelCase契约不符而工具超时，不计通过，修正后另批复验；两批原始证据均保留。元数据请求最多2项并发，图片正文另复用既有全局4槽队列；工作区已移除界面中容易误认为全部请求上限的“同时2项”。

## 2026-10-26 未评分查询只读准备（部署验收待完成）

固定Moebooru提交的[查询解析](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/tag/parse_methods.rb)将`-vote:账号`解析为缺评分记录筛选，[SQL生成](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/sql_methods.rb)使用该账号的左连接与空记录条件；[评分模型](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/vote_methods.rb)在0操作时移除评分记录。三份原始UTF-8重新计算Git blob身份，与固定目录元数据一致。目标帮助页本批网页工具仍读取失败，不据此证明部署缺失或沿用上游为当前契约。

工作区新增明确样本ID的只读诊断：两轮精确可见目标无评分映射、`id:目标 -vote:账号`匹配、同查询排除既有评分3对照、正向锚点确认；最多8次串行GET，共用每站单操作／20秒与每响应256KiB。账号／用户名／锚点由Rust会话绑定，IPC不接受URL或账号材料。失败、取消、关闭与旧会话不发布成功，不创建镜像核验／写回许可；全部通过仍只显示观测，不归一为0。

普通651／全特性692（各13 ignored）、25项Provider／57项读取器、14项前端模型与八个新增原生场景、原样本／分页／续读及隔离库审计通过。本批全为离线／合成，没有真实目标站未评分筛选查询、网站未评分对照或源站写回，真实部署待用户在本地入口核对。证据追加[账号样本](docs/validation/account-samples-2026-10-18.json) `unvoted_probe_2026_10_26`；原件在项目专属runtime目录，不包含账号秘密。

## 2026-10-24 账号只读样本用户反馈

26日开发接入增量（不是新增真实部署证据）：基于下段用户已更正的评分2且非收藏反馈，工作区单图核验在原有结束锚点后允许归一为`my_vote=2/favorite=false`，保留镜像行与元数据，仅退出收藏列表；未决队列复用相同只读证据区分目标／基准／冲突，不发送操作。评分1、无映射与缺图仍未知；任意ID样本观测仍零业务写入。普通644／全特性685（各13 ignored）、完整前端／工具及三类合成原生／隔离库审计通过，已进入26日普通A；不能当作真实旧收藏降分、失效或跨账号验收。[限定证据](docs/validation/account-samples-2026-10-18.json)。

用户在本地普通Release（SHA `8a43c…8944`）输入凭据并连接已有镜像：#665115返回个人评分2／lowerScoreObserved，#1270384返回无个人评分映射／noVoteEvidence；后者仍不当作0、未评分或取消收藏。用户最终更正#665115不在网站“我的收藏”，暂无评分1样本；先前“在收藏中”的回答已撤回，不作为契约证据。只有本地UI反馈，未采集账号身份、凭据或原始HTTP响应，也未写源站；不扩展为收藏全量等价、完整分页或失效／双账号证明。[范围与原文](docs/validation/account-samples-2026-10-18.json)。

同日B版分页探针误用了旧`fav:账号`，用户反馈首页0条、短页、首批与锚点复核通过。此结果只属于旧fav查询，不能证明网站收藏为空，更不能作为完整分页证据；原镜像保留。该实现及文案错误已明确记录，修正候选改用已有网站入口旁证支持的`vote:3:账号 order:id_desc`，并在DTO绑定查询类型；真实修正查询结果另记，不回写解释旧结果。旧fav与网站评分3入口的区别原见下方2026-10-12证据。

同日修正后的普通C由用户反馈评分3三页24／24／24、72条且无缺映射；普通D的分批镜像读取由48推进96，后续至432条仍为批次窗口，用户因收藏较多停止。没有末页、全量稳定快照、失效／双账号或写回证据。成功路径的首页／末页／锚点复核来自经验证实现与UI成功的推断，未采集私人HTTP轨迹；已保存本地反馈与对应程序摘要。

2026-10-26恢复后用户在普通D继续反馈“最近一次读取：4080 · 达到本批读取窗口，仍非完整集合”，网站未见总条数；因点击次数太多仍未读到末页。仅扩大同一分批读取的条目规模反馈，不升级完整集合、原始HTTP、真实失效或写回证据。[反馈原文](docs/validation/account-samples-2026-10-18.json)。由此准备明确点击启动的连续批次读取，原每批两页／24条、边界复核与10000条镜像上限不变，普通部署路径不增加接口。

## 2026-10-19 定向复验

本轮修改预览下载／明确重试的本地所有权后，使用本机独立XDG对一张yande.re匿名Safe预览做六阶段保存／重启／损坏／缺失／明确重试／再重启，20611B正文、SHA和旧记录／无第三任务审计通过。沿用既有API／CDN与预览预算，未扩大契约，未验证账号或Konachan；[证据](docs/validation/saved-post-lifecycle-2026-10-19.json)。

## 当前能力矩阵

下表汇总既有逐项取证日期；Konachan列保留早期未接入时的边界，当前有限网页浏览／预览以本页开头矩阵、能力目录和STATUS为准。下方历史“未验证”不撤销已接受的基础浏览，也不证明账号／高清等新增能力可用。

| 能力／路径 | yande.re 当前实现与最近证据 | Konachan |
| --- | --- | --- |
| 匿名列表／基础搜索 API | 2026-10-12采用post.json v2＋include_tags，读取posts与tags；Safe前两页等专项通过 | 2026-10-31 fix4浏览器固定API为200 JSON、Rust为403挑战；有界原生固定单条及两页各1条Safe元数据（不同ID）已获用户成功反馈；普通读取未开放 |
| 列表／搜索网页 | DOM图片ID与独立注册JSON、分页链接校验；已有真实读取／KDE证据，不执行抓取脚本 | 原生窗口已有正常列表反馈；Rust网页结构／分页契约未验，不套用yande.re结构 |
| 按ID重开 API／网页 | 精确身份／当前分级校验，正常缺图与隐藏返回空结果；收藏／历史已有应用入口 | 未验证，保留本地记录，不虚构站点样本 |
| 标签前缀 API／网页 | 两路径已独立验证，自动有限回退已接入；2026-10-12元数据IPC复验通过 | 未验证／未开放 |
| 标签类型 API／网页 | 同次响应映射一般／画师／作品／角色，未知类型保留 | 未验证 |
| 投稿者／原始来源／变体声明 | 已接入公开元数据及链接校验；来源不等于画师，字段声明不证明正文 | 未验证 |
| 预览CDN | assets.yande.re受控JPEG路径，真实读取／解码及两进程冷热缓存有证据；2026-10-12追加真实预览保存／核验／清缓存保护与重启恢复，见[下载批次](docs/validation/download-writer-2026-10-12.md#持久任务与真实预览保存追加批次)，不证明高清CDN可用 | V3用户确认.com分片预览单张匿名Rust读取／JPEG解码成功（20207B、300×210）；正式资源许可、呈现与缓存未开放／未验 |
| Sample／JPEG高清／原文件正文 | 2026-10-14两张Safe图片的当前API及files.yande.re/sample JPEG均HTTP200，字节／完整解码／尺寸通过，见[新正文证据](docs/validation/sample-body-source-2026-10-14.json)；Sample JPEG限定保存已通过本机可见WebView四阶段（保存／重启核验／隔离损坏／缺失），见[应用证据](docs/validation/sample-download-ui-2026-10-14.json)。仅API匹配候选、8MiB、16k／64MP，下载共用预览网络预算，原图／实体输入／竞争仍未验；Linux进程内目录已补KDE合成选择响应三阶段，源站正文契约不因此扩大。2026-10-14专用JPEG已补3张Safe正文／完整解码及应用四阶段；新增JPEG／PNG原文件正样本、MD5正文核验与六阶段应用恢复；只接image路径的8MiB有界JPEG／PNG，2026-10-17 JPEG原文件按9343190B真实正文与六阶段／备份验证开放至16MiB，PNG／Sample／专用JPEG仍8MiB；超过已开放上限及持续竞争仍未验，不沿用旧超时为当前状态 | 未验证 |
| 自动API→网页故障恢复 | 列表／单图／补全逻辑有模拟；真实复验自动走API，不能说真实故障恢复已过 | Rust两路仍受限，不将浏览器实验作为自动回退 |
| 明确高清查看 | 2026-10-16现有Safe ID两张PNG、两张专用JPEG及一张原JPEG正文／解码／原MD5复验通过；Sample／专用JPEG／原JPEG／静态PNG原文件的可见查看／WebKit合成像素／返回取消通过，见[查看证据](docs/validation/viewer-variants-2026-10-16.json)。仅当前API token、8MiB／4096／16Mi像素、单高清租约，实际头部先约束尺寸；APNG拒绝，透明／16位PNG仅离线解码，更大图片／持续竞争／实体输入／最终显示未验 | 未验证 |
| 总分／尺寸／站点比例与部分排序 | 2026-10-11分别有目标部署专项；多数仅Safe、无用户标签短分页 | 未验证 |
| 热门24h／日／周／月 | 2026-10-12四种API及Rust读取通过；单批≤40、分级在Rust过滤，+09:00日历周期。入口／保存恢复及可见WebView自动冒烟通过；网页／实体输入等未验 | 未验证 |
| 随机／独立标签页 | 有上游／旧资料线索，无完整部署／应用验收 | 未验证 |
| 登录／稳定账号／安全存储 | 身份检查及真实拒绝／用户成功反馈已有；内存只读连接须身份／评分3样本／锚点通过。用户确认关闭重开、退出及当前Linux带会话进程重启后无会话、原账号重新认证恢复旧镜像；真实失效／双账号与平台安全存储未验，见镜像恢复批次 | 身份检查在请求前拒绝，通行候选不等于认证 |
| 既有收藏／个人评分读取 | 有界真实Provider／IPC／UI已接入，每次两页×24条评分3、Filtered／Limited、每页锚点复核；用户反馈48条／分页通过。前轮评分2、结束复核及6条网站包含对照保留；单图实验Provider／IPC／UI已有；26日工作区依据24日评分2非收藏反馈扩展评分2权威读回（不删除记录），评分1／无映射／缺图仍未知，普通D仅确认评分3；评分1／全量对应／完整分页／隐藏／删除、真实账号单图及后台验收仍缺，见镜像追加批次 | 同一离线基础不证明此站契约，生产未验证 |
| 写回／撤销／冲突恢复 | 2026-10-29：账号A／#1270384受控0→3→0由用户手动确认源站评分／取消正常，本地两条同步记录均confirmed，恢复0；现有POST /post/vote.json实现及强化权威读回支持该成功路径。未采集HTTP报文，不单独宣称CSRF细节通过。普通详情同一审阅／确认／持久协调器的0→3→0及恢复也获用户验收，普通库两条confirmed；退出／重启不自动登录、重新认证保留记录通过。本批真实评分后受控丢回执unknown、普通重启重新认证只读核验原记录及显式恢复0通过；2026-10-30真实网站临时2触发前置冲突、冲突持续可见／再次只读核验、网站改3后原记录只读确认和普通恢复0通过；其他隔离／恢复未验，不宣称自然断网／超时通过；[本批证据](docs/validation/account-viewer-selection-2026-10-18.json)。基准1／2／未知拒绝，未知不自动重发 | 未验证 |

证据入口：[双路径](docs/validation/dual-path-2026-10-10.md)、[API v2](docs/validation/api-v2-2026-10-12.md)、[按ID网页](docs/validation/lookup-webpage-2026-10-12.md)、[标签网页](docs/validation/tag-webpage-2026-10-12.md)、[有限回退](docs/validation/tag-fallback-2026-10-12.md)、[真实IPC](docs/validation/desktop-metadata-2026-10-12.md)、[真实缓存](docs/validation/preview-cache-live-2026-10-12.md)、[Sample阻碍／写盘](docs/validation/download-writer-2026-10-12.md)。

## 已验证的查询语义

2026-10-18开发接入补充（**不是新增真实源站契约证据**）：新增任意明确ID的只读样本入口，绑定既有内存会话，复用`Query::Post`单图读取及结束`Query::Anchor`复核，不引入新路由／认证方法，不创建镜像核验许可、不修改镜像或写回。只返回会话代次／图片ID／有限观测，评分1／2仅作观测，无映射不推断0，缺图不推断删除。普通598／测试636、严格Clippy及合成原生10路由／零写入通过；本批没有真实HTTP／账号读取。评分2 #665115及未评分 #1270384仍是用户待核对线索，评分1缺样本，完整集合与两页48条窗口均未改变。证据见[样本入口](docs/validation/account-samples-2026-10-18.json)。

以下仅适用于记录所述yande.re部署、范围和日期。真实API／网页集合与顺序存在差异；不能推断逐页等价、完整稳定快照或全部分级组合可用。

| 项 | 当前语义与保护 | 证据 |
| --- | --- | --- |
| 搜索／分级／分页 | 最多2项字面包含／负号排除；标签框识别order／score／width／height／ratio／rating并转为既有SearchSpec字段，不透传任意元语法；同查询固定读取路径，切换重开第一页 | [搜索](docs/validation/tag-search-2026-10-11.md) |
| 发布顺序 | 旧到新用order:id，候选id_asc被部署忽略；默认新到旧沿用站点，网页页内ID不保证降序；ID不等于精确发布时间 | [发布顺序](docs/validation/order-2026-10-11.md) |
| 总分排序 | order:score／score_asc，允许同分，逆序报错；同分跨页重复／漏项不由客户端去重消除 | [总分](docs/validation/score-2026-10-11.md) |
| 面积排序 | mpixels／mpixels_asc；正宽高、排除flash标签，u64宽×高校验，不重新排序掩盖契约错误 | [面积](docs/validation/area-2026-10-11.md) |
| 宽高比排序 | landscape降序按精确交叉乘积校验；portrait升序补读有逆序反例，两路径升序请求前拒绝 | [比例反例](docs/validation/ratio-2026-10-11.md) |
| 总分范围 | 单边／闭区间／相等，±1000000000整数；真实超界报契约错误；负范围有空结果证据，不宣称发现负分图 | [范围](docs/validation/score-range-2026-10-11.md) |
| 宽高范围 | 单边／闭区间／相等，1–100000整数；另一轴保正尺寸、排除flash，几何条件合成避免覆盖；越界报错 | [宽高](docs/validation/dimensions-2026-10-11.md) |
| 站点比例范围 | 0.01–100、最多3位小数；以宽÷高四舍五入到千分单位匹配，不是精确比例区间；输入超精度拒绝 | [比例范围](docs/validation/aspect-range-2026-10-11.md) |
| 标签前缀 | name=字面前缀*；name_pattern部署被忽略，name字面值为包含匹配，不可称精确；300ms防抖、8项、至少2字符 | [API补全](docs/validation/tag-completion-2026-10-11.md)、[网页补全](docs/validation/tag-webpage-2026-10-12.md) |
| 标签类型 | 一般0／artist1／copyright3／character4；API v2字符串映射／网页register_tags校验，circle等未知保留；count为全站总数 | [网页类型](docs/validation/tag-types-2026-10-12.md)、[API类型](docs/validation/api-v2-2026-10-12.md) |
| 文件变体／来源 | Preview正文尺寸与列表显示尺寸分开；Sample／JPEG／原文件只声明尺寸格式字节，未知不补猜；source不是画师身份 | [变体](docs/validation/variants-2026-10-12.md)、[链接](docs/validation/links-2026-10-12.md) |

yande.re 默认 API 优先；仅对已验证能力允许一次网页回退。此规则不适用于当前 Konachan 固定网页路径。列表路由允许access_restricted／endpoint_unavailable／unexpected_response／contract，补全另允许tag_contract；有效空结果、network／超时、限流、取消／繁忙等不借换路径重试。补全两路共用8秒总预算。错误码以源码为准，身份／登录失败不当匿名空结果。详见providers.rs、providers/tags.rs及对应记录。

HTML仅解析校验过的DOM／独立JSON；挑战／登录／布局变化／解析失败是错误。预览固定HTTPS域名／路径、禁重定向和任意URL／本地文件；凭据不送CDN。unknown分级不误归Safe，热门或混合结果也需执行全局分级。

## 2026-10-31：上传时段评分排行

用户要求热门改为选定日／周／月上传图片的当前总分降序列表，可翻页。新查询为结构化Discovery::RankedPeriod，经现有SearchSpec／list_url生成`date:YYYY-MM-DD..YYYY-MM-DD order:score`，走普通typed API及现有分页／代次／预览链路；不使用popular接口，不在客户端拼凑有限热门批次。日期按UTC，周一至周日、完整日历月，日期范围端点均包含；Rust逐项校验created_at半开时间边界及页内总分降序，先核验全部响应再做全局分级。仅API／自动连接开放，显式网页和离线明确报错，不静默回退。

部署核验固定2026-10-10，日／周／月各两页、每页24，匿名元数据GET共6次通过；不读取图片、不登录或写源站。首轮沿用旧热门+09:00边界被ranking_contract拒绝，原始created_at显示date查询实际按UTC，修正后复验通过。证据为[当前候选领域记录](docs/validation/final-local-package-2026-10-31.json)及本机`.tools/runtime/period-ranking-utc-2026-10-31/report.json`，失败批次保留。上游[日期条件](https://github.com/moebooru/moebooru/blob/master/app/models/post/sql_methods.rb)仅作为调查线索，部署结论来自本次响应。

当前总分可变，同分分页仍可能重复或漏项；继续使用既有去重／继续翻页提示，不声称稳定或完整排名快照。时段内新增投票排行未实现。旧Recent／Calendar保存搜索保留旧popular语义并明确标为旧源站热门，不自动改写用户规则；下节旧契约仅适用这些兼容查询。

### 2026-10-31 筛选与年度增量

当前源码新增年度 RankedPeriod（UTC 1月1日至12月31日）、独立 `dateRange`（可单端，双端包含）及 `Sort::Random`。日期与随机仅走 API；不自动网页回退或离线模拟。旧 Calendar／Recent 保持兼容，旧 Discovery::Random 仍拒绝，新随机统一由排序字段表达。未选择日期时不序列化新字段。

匿名生产链路复验：年度两页各24张、标签＋宽高＋比例＋日期的发布顺序24张通过；随机组合返回合法空批，无附加几何／日期的Safe随机两批分别20／23张。随机来自 `order:random`，单批后 `hasNext=false`，界面用“换一批”和“本批暂无匹配图片”；空批不证明全部匹配集合为空，不在客户端随机重排或自动补足。上游语法线索见 [Moebooru SQL](https://github.com/moebooru/moebooru/blob/master/app/models/post/sql_methods.rb)，部署证据见 [本轮验证](docs/validation/filter-polish-2026-10-31.json)。不含图片正文、真实账号或写回。

新年周期、随机或日期条件会进入历史／保存筛选；旧程序不能解析这些新条件。回退旧程序需使用升级前备份，不能将新增规则数据直接交给旧版读取。本轮旧普通试用包保持原身份。

## 已接入：热门契约

关联M0-03／M1-01／M2-06。2026-10-12匿名GET四种接口、过滤／分页反例及真实Rust管线复验，见[报告](docs/validation/popular-contract-2026-10-12.md)和[JSON](docs/validation/popular-contract-2026-10-12.json)。旧40条记录仅历史线索，本轮使用新样本。

| 周期 | 已采用契约 |
| --- | --- |
| 最近24h | GET /post/popular_recent.json?period=1d，按站点入列窗口选图并按当前总分降序；样本含更早上传图片，不按created_at校验24h，也不称新增投票排行。index_timestamp窗口依据固定上游，响应不暴露该字段，精确窗口不能独立验算 |
| 日／周／月 | GET /post/popular_by_day／week／month.json，加year／month／day；上传时间落入站点+09:00日历窗口，周一至周日、完整日历月；Rust逐项校验半开区间及总分降序 |
| 过滤与结束 | 所测tags=rating:safe、不存在标签、page=2＆limit=3均不改变原集合；无可靠分页。固定limit=40、page=1，Rust先验全批后应用分级，unknown只在All显示，不补足隐藏项。hasNext=false表示该有限批结束，不代表全周期图片总量≤40 |
| 不支持／错误 | 不合并标签／尺寸／比例／总分范围或排序方向；显式网页偏好在请求前报错，自动只走热门API，不回退为普通搜索；离线不模拟热门。400HTML／非JSON／坏结构／缺字段／超量／日期或顺序越界均是错误 |

已接入同一SearchSpec／全局分级／代次／受控预览和保存搜索／首页／历史，点热门图标签明确转普通搜索。可见WebView自动热门交互／解码／重启恢复已验；实体交互、热门网页及Konachan仍未验；随机与Vote排序另行核验。

## Konachan验证与账号边界

当前匿名网页通行与基础图库交互已有用户验收，使用隔离Electron同会话读取，不向Rust迁移通行Cookie。用户接受5分钟采样作为本轮稳定性基线；该决定不授予账号身份或写回许可。账号继续沿当前网页角色核验独立契约，不读日常浏览器凭据，不伪装指纹／代理轮换／自动解题，不重启旧失败路线。

账号必须确认稳定远端ID。部署评分范围、最高分与收藏耦合、集合完整性、网页CSRF／方法／回执逐站验证；旧帮助的+1／-1与上游0–3不能混用。操作持久化后同图串行／合并，超时先读回核验；账号切换暂停旧队列，远端缺项待核验，不删本地收藏／文件。真实写回须专门授权、记录并恢复原状态；既有[受控单图真实成功与恢复](docs/validation/account-viewer-selection-2026-10-18.json)属于yande.re，不能作为Konachan账号契约证据。

2026-10-12账号镜像轮次匿名读取官方帮助和固定版本user／post控制器，均HTTP200；官方旧帮助仍描述+1／-1，固定上游普通个人评分为0–3。上游user/check在密码失败时也返回公开id／name／exists，不能据此生成Authenticated；成功响应含凭据相关字段，未来只规范化身份与业务证据，原始响应不得入库／日志。此次没有认证请求或集合数据读取。来源摘要／哈希、21项新增离线扫描／取消／恢复测试与仍缺的部署证据见[镜像报告](docs/validation/account-mirror-2026-10-12.md)。

## 官方与上游来源的证据层级

2026-10-12初批[身份检查实验](docs/validation/identity-check-2026-10-12.md)：目标GET user/check.json负例404，POST不存在账号负例HTTP200，`success=true`而`response=unknown-user`／`exists=false`；实际Rust管线及可见WebView拒绝／清空／取消／重试通过，成功分支当时仅合成验证。

同日[追加有限只读检查](docs/validation/identity-check-2026-10-12.md#本地成功身份与有限收藏只读检查追加批次)：用户本地反馈成功身份；Cookie候选未获范围合格会话，读取前停止，未采集头值、未放宽范围。匿名GET /post.json的form正文带不存在标签／v2参数返回HTTP200、33字节posts／tags／votes空结构，确认部署解析GET正文。最终仅在单次检查内保留成功响应的派生认证材料，以form正文login／password_hash访问固定GET列表，URL只含公开参数、无Cookie／CDN／重定向；用户反馈两页3／3、6条最高个人评分3及跨页ID递减通过。来源为本地界面反馈，没有私人原始响应／机器回执；不将有限样本提升为完整集合、网站收藏耦合／其他评分／失效证据。applicationLogin仍false，不生成生产登录或镜像许可；身份单独模式仍立即丢弃材料。两站生产会话、安全存储及完整集合／单图契约仍待验。

同日[评分与集合追加批次](docs/validation/identity-check-2026-10-12.md#评分与集合语义追加批次)：固定上游user/show的收藏入口为vote:3:name order:vote，user模型的近期收藏／收藏计数也读取个人评分3；fav查询另连接favorites表，不能据旧fav结果断言网站收藏。新增最多7次列表请求的本地实验与结束锚点复核；匿名不存在账号的fav／评分1／评分2／ID＋评分查询均HTTP200、33字节空v2结构。用户本地反馈评分3两页6条、旧fav第一页0条、评分1／2为0／3条、结束评分3锚点通过；随后用户确认6个最高评分样本均属于网站收藏，增加有限网站对照、评分2及结束复核正向证据；评分1／全量双向对应／完整集合／真实失效仍缺，不升级为生产契约。

同日[内存会话与有界镜像接入](docs/validation/account-mirror-2026-10-12.md#内存会话与有界镜像接入追加批次)：复用已核验固定正文认证与评分3读取结构，新连接须样本及同图同分锚点通过，每页提交前再次复核；每次两页×24条固定Filtered覆盖。用户在隔离普通Release反馈48条／上限、镜像第二页、关闭重开列表保留及退出恢复输入框通过。证据仅本地界面反馈，无私人原始响应；没有源站写入。受限窗口不提升为全量契约，实际双账号、重启、失效、完整分页与平台安全存储继续单列待验。

同日[镜像恢复批次](docs/validation/account-mirror-2026-10-12.md#重启恢复入口与登录准备失败追加批次)：HTTP契约／窗口未变，新增认证后仅连接旧镜像。用户确认未刷新而恢复旧48条／第二页；带会话进程结束／重启后无身份或私有列表、原账号重新认证仍恢复旧镜像。限定当前Linux单账号用户反馈，实际双账号无第二账号，真实失效／完整集合与其他平台继续待验。

同日[单图实验批次](docs/validation/account-verification-2026-10-12.md#有界单图读取实验追加批次)：匿名精确单图GET／v2／include_votes／limit=1返回公开Safe图片及空votes，缺项负例返回正常空结构，两次均HTTP200。新增仅核验已有镜像的固定单图读取与结束锚点复核，评分3可确认旧状态，较低分／缺映射／缺图保留并待核验；空映射不推断零分，缺图不推断删除。离线与原生WebView合成IPC通过，真实账号单图／失效和较低分取消收藏语义仍待验；没有源站写入或扩大集合窗口。

- 目标官方线索：[yande.re API](https://yande.re/help/api)、[v2 wiki](https://yande.re/wiki/show?title=api_v2)、[搜索帮助](https://yande.re/help/cheatsheet)、[Konachan API](https://konachan.com/help/api)、[搜索帮助](https://konachan.com/help/cheatsheet)。既有网页工具失败与本机HTTPS成功分别记录，官方描述不替代部署样本。
- Moebooru固定研究提交为9b008e51df05449e5fbacc003b5a48c353f2d02e，模型／前端／模板／ISC已核对；早期控制器／路由读取master，未宣称同次固定版本核验。后续固定／master旁证各见 dated 报告与[整理前全文](docs/history/2026-10-12/SOURCE_ADAPTER_REVIEW.md.txt)。
- 上游是字段／路由线索，不代表两站部署版本。直接复制代码／素材须保留具体来源许可；当前favicon与固定版本字节一致，见[图标说明](src-tauri/icons/README.md)。
- 热门轮次只有匿名热门读取／有限可见WebView自动事件；账号镜像轮次仅匿名文档／上游复核与离线业务验证。均无真实认证、账号秘密或源站写入；旧报告的缺项不自动成为当前实现状态。

2026-10-13 21:05接续：性能专用匿名读取补验从既有yande.re Safe API／24条页取得13页样本，去重并固定300个条目交给同一当前网格；120秒及30分钟完整解码观察、60个长程检查点及专属库检查通过（资源PSS仍+63.1MiB，未冻结预算），见[记录](docs/validation/live-grid-2026-10-13.json)。前两次60秒294/299覆盖不足均未通过。该实验不改变生产分页契约，不证明集合完整性或账号身份，未读Cookie／浏览器凭据，未做评分／收藏写回；账号权威单图3／低分／零分／缺项／失效前置仍缺。


## 专用JPEG正文与有限应用入口（2026-10-14）

先读取Moebooru上游[API字段](https://github.com/moebooru/moebooru/blob/master/app/models/post/api_methods.rb)和[JPEG生成／回退](https://github.com/moebooru/moebooru/blob/master/app/models/post/file_methods.rb)作为线索；本轮文档工具未能读取目标help/api，不据此证明目标部署状态。目标契约另用当前Rust匿名Safe按ID API v2与专用files.yande.re/jpeg、固定主机／ID／路径／大小／尺寸、HTTP200与JPEG完整解码独立验证；上游代码不代替部署证据。

#1270237为2128553字节／4000×2250；一页24条候选中#1270411为446721／2200×1384，#1270347为636894／1920×1080，均与声明一致。#1262252、#1270339、#1270338的候选不属于专用jpeg路径而拒绝，不猜替代域或把原文件回退当已验JPEG；未保存原始API全文。证据：[首批](docs/validation/jpeg-contract-2026-10-14.json)、[拒绝批次](docs/validation/jpeg-current-contract-2026-10-14.json)、[当前正样本](docs/validation/jpeg-latest-contract-2026-10-14.json)。

生产仅API当前资源token／完整JPEG声明／专用jpeg路径，8MiB、16k／64MP，沿用Sample匿名客户端、共享网络额度与完整文件提交；网页／离线／其他站点／原文件保持关闭。015明确jpeg变体，取消／重启核验与现有受控图片备份复用。KDE四阶段及原件摘要／SQLite核验见[应用回执](docs/validation/jpeg-download-ui-2026-10-14.json)，不代表实体输入、持续竞争、完整原文件、其他平台或全部JPEG回退路径通过。研究程序API v2候选解析曾误用旧数组入口，改为生产parse_api_list后复验，不把工具错误记为源站契约失败。

## 有界JPEG原文件与正文摘要（2026-10-14，21:09接续批次）

上游[API字段](https://github.com/moebooru/moebooru/blob/master/app/models/post/api_methods.rb)和[文件地址生成](https://github.com/moebooru/moebooru/blob/master/app/models/post/image_store/local2.rb)只作为线索；目标help/api本轮读取404，不证明目标接口不存在。目标部署另以Rust匿名Safe按ID API v2、image路由／ID／32位小写MD5匹配、HTTP200、JPEG完整解码／尺寸与原始字节验证。#1270467为5160496B、#1270466为5232693B、#1262252为1562391B；#1270237当前为PNG，拒绝原JPEG入口。真实正文MD5与声明一致，证据见[契约批次](docs/validation/original-jpeg-contract-2026-10-14.json)。

生产仅当前API可信token；JPEG格式、8MiB／16k／64MP、image路径与声明MD5，原始字节在保存线程再次核对MD5并完整解码后提交。新增md-5 0.10.6仅作源站文件摘要核对，持久回执仍SHA-256；不用于认证。016原文件变体保留旧记录及任务ID高水位；继承原目录授权、进度、取消、明确重试和受控备份演练。KDE保存／重启／隔离损坏／缺失／明确重试／再重启六阶段、PNG拒绝及原件SHA审计通过，见[应用证据](docs/validation/original-jpeg-download-ui-2026-10-14.json)。网页／离线／其他站点、PNG及更大正文仍关闭，高清显示、持久授权、实体输入、真实故障与完整性能预算未验。

## 有界PNG原文件与格式持久化（2026-10-14接续批次）

沿用上述原文件路由与MD5身份约束，先研究后开放PNG。最新Safe页候选读取曾失败，原日志只保留candidate_metadata_read，不能归因为挑战或整站故障；固定已知公开Safe ID1270411／1270347当前API各HTTP200，PNG正文1767407／2882693B、MIME／签名／IEND边界／完整解码／尺寸／原始MD5均通过，见[PNG契约](docs/validation/original-png-contract-2026-10-14.json)。旧研究方法文字仍写JPEG，结构化附注已明确实际PNG解码，不改历史原始日志。

当前API允许有界JPEG／PNG原文件；Sample与专用JPEG仍只接受JPEG。017新增独立format，旧记录默认JPEG且路径／修订／序号不改；文件扩展名、Native MIME／解码／提交、重启核验与受控备份使用持久格式，13–16源快照只读补默认JPEG。远端格式变化不沿旧记录重放，也不把PNG写成jpg。PNG六阶段、格式／SHA与旧记录审计通过；JPEG在17格式链路复验通过，见[PNG应用](docs/validation/original-png-download-ui-2026-10-14.json)与[JPEG回归](docs/validation/original-jpeg-format17-ui-2026-10-14.json)。PNG竞争批次首张预览前超时0任务，不作PNG竞争失败或通过，见[失败边界](docs/validation/original-png-competition-2026-10-14.json)。更大正文、Range、高清显示／持续预算／实体输入／持久授权与其他平台仍未验。


## 2026-10-15单Sample的Range／If-Range调查

方法：独立Rust range_probe复用匿名client／Safe按ID／Sample地址校验，单图5请求、无重定向或凭据、identity编码、有界完整JPEG解码与范围字节对照。yande.re #1270237当前files.yande.re Sample366779B，普通前1024与匹配强ETag后1024均精确206，不同If-Range返回与基线相同整份200；206的Accept-Ranges缺失不影响已观察范围。见[领域方法](docs/validation/download-writer-2026-10-12.md#单张sample的range只读契约2026-10-15)与[脱敏机器回执](docs/validation/range-contract-2026-10-15.json)。仅该地址／日期的读取证据，不是全部CDN／专用JPEG／原文件／Konachan或续传生产验收；416／正文变化／弱或日期校验器、断流与持久部分文件恢复未验，生产续传保持关闭。

19:40自然恢复后追加两进程隔离Sample原型：完整参考解码／SHA通过，第二次完整请求在应用读取81453B后停止，持久前65536B；新进程重取Safe元数据、核验绑定和片段，以强If-Range请求65536–366778，收到精确206／301243B，经现有FileTransaction合成为366779B，与参考逐字节／SHA一致。见[原型证据](docs/validation/resume-prototype-2026-10-15.json)及[恢复协议](docs/validation/download-writer-2026-10-12.md#隔离部分文件恢复协议原型2026-10-15)。这是单Sample／已取得完整参考摘要的诊断原型，生产入口／旧.part清理不变，无数据库迁移；真实416／正文变化／异常断流／掉电、其他变体和生产任务恢复仍未验。

2026-10-16追加[热门分级／窄窗复验](docs/validation/popular-contract-2026-10-12.md#四周期四分级窄窗与恢复追加复验2026-10-16)：同一生产API／批内过滤，四周期×四分级16组完整虚拟窗口覆盖和Safe日热门查看／首页重启通过。当前固定周／月批次Safe为0，旧周Safe1不当今日保证；不补足、不把空分级当空周期。近期入列字段仍缺，UI已明确精确起止不可独立核验；没有新接口、真实账号或写入、非Safe图片正文／实体输入／跨平台证据。

## 较大JPEG原文件追加（2026-10-17）

匿名Safe两页各24条元数据中取得#1270585，API v2按ID重新确认Safe、files.yande.re/image路径／ID／MD5及完整声明。独立Rust原型沿用8秒连接／20秒请求，16MiB硬上限；HTTP200、9343190B、4962×3508、完整JPEG解码及MD5核验通过，SHA256为e666ec07…37300fe，约3.006秒。见[契约与应用证据](docs/validation/original-large-jpeg-2026-10-17.json)。

生产仅将JPEG原文件保存提高至16MiB，PNG／Sample／专用JPEG仍8MiB；查看仍8MiB／4096／16Mi像素。已补实际详情按钮保存与同目录重启／损坏／缺失／明确重试／重启六阶段，独立持久备份及下一进程发现／核验；不自动加载原图、不复用原文件为专用JPEG、不开放Range。仅当前样本与本机KDE，未扩大为全格式／所有大图／持续源站竞争或平台验收；其他JPEG边界有离线保护，未假称真实取证。

## 源站数值到Core Post的IPC边界（2026-10-17）

共用API／HTML解析现在拒绝不能安全表示为JS整数的源站ID（仅1～9007199254740991）和总分（±9007199254740991）；非法值返回contract，不舍入、截断或视为空列表。源站数值反例实红／修复后正负边界与全回归通过，这是本客户端数值DTO的范围，不是目标站点最大ID／评分证据；本地v1／SQLite完整i64及独立无损IPC不变。普通Release及原生保护已恢复；新授权接续已补单张Safe #1270237元数据HTTP200／共用身份与数值校验通过，总分9原样保留；不请求CDN或图片正文，见[补验记录](docs/validation/source-numeric-2026-10-17.json)。一张正常样本不代表目标部署的数值上限。


2026-10-26后续用户在普通E反馈#1270384无个人评分映射，强化未评分查询与评分3正反对照前后两轮通过，并确认网站个人评分为空且不在我的收藏。仅该日期／目标的本地反馈，无私人HTTP轨迹；普通无映射仍Unknown。受控account-write实现每次重复强化证明后才形成独立未评分0证据，默认关闭，无目标POST、CSRF、真实写回或恢复验证；详见账号样本与同步队列报告。用户同日接受当前本机读取、末页专项后移的决定是验收取舍，不是全量源站契约证据。

## 1.0.2 投稿者公开读取（2026-10-31）

匿名只读实测 `GET /user.json?name=fireattack` 返回部分匹配名称，必须在有界响应中选择名称完全一致且 ID 有效的唯一记录；`id=7576` 查询仅返回同一名称与 ID。`GET /user/show/7576` 返回 302 到站内登录页，未跟随，也不视为公开空资料。产品仅展示公开接口实际返回的名称、ID，并说明完整资料需源站登录。

`GET /post.json?tags=user%3Afireattack&limit=1&api_version=2&include_tags=1` 返回 `posts` 与分类 `tags`，投稿 author 与指定名称一致。`SearchSpec.uploader` 为独立字段，名称不允许空白、控制符、元标签或通配符；Rust 固定站点与参数编码，API 路径核对返回投稿者，不将其作为画师。继续使用现有有界分页、分级和匿名 CDN 资源通道；未开放投稿者网页回退，不探测真实收藏／评分写入。
