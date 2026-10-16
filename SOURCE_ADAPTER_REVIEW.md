# 源站能力与契约审视

整理基线：2026-10-14；最近正文／查看增量：2026-10-16。此文件是**当前实现采用的能力／语义与证据边界**，不是接口可用性的实时保证；矩阵内日期是各能力实际取证日期。任务清单见[TODO](TODO.md)，逐轮报告／JSON见[验证索引](docs/validation/README.md)，原研究全文见[历史快照](docs/history/README.md)。

接入能力时先定位下表已验证的站点／路径，再读对应部署样本与错误边界；未验证路径保持关闭。账号权威读取先于写回、正文与目录提交先于完整下载UI；具体生产开放前置只维护在[TODO任务卡](TODO.md#主交付任务卡)。网络条件未变时不重复探测，离线替身与上游文档不能升级为目标部署证据。

## 当前能力矩阵

| 能力／路径 | yande.re 当前实现与最近证据 | Konachan |
| --- | --- | --- |
| 匿名列表／基础搜索 API | 2026-10-12采用post.json v2＋include_tags，读取posts与tags；Safe前两页等专项通过 | 最近应用实测2026-10-10为403，未启用正常读取 |
| 列表／搜索网页 | DOM图片ID与独立注册JSON、分页链接校验；已有真实读取／KDE证据，不执行抓取脚本 | 正常HTML未取得，不套用yande.re结构 |
| 按ID重开 API／网页 | 精确身份／当前分级校验，正常缺图与隐藏返回空结果；收藏／历史已有应用入口 | 未验证，保留本地记录，不虚构站点样本 |
| 标签前缀 API／网页 | 两路径已独立验证，自动有限回退已接入；2026-10-12元数据IPC复验通过 | 未验证／未开放 |
| 标签类型 API／网页 | 同次响应映射一般／画师／作品／角色，未知类型保留 | 未验证 |
| 投稿者／原始来源／变体声明 | 已接入公开元数据及链接校验；来源不等于画师，字段声明不证明正文 | 未验证 |
| 预览CDN | assets.yande.re受控JPEG路径，真实读取／解码及两进程冷热缓存有证据；2026-10-12追加真实预览保存／核验／清缓存保护与重启恢复，见[下载批次](docs/validation/download-writer-2026-10-12.md#持久任务与真实预览保存追加批次)，不证明高清CDN可用 | 资源白名单未开放，未验证 |
| Sample／JPEG高清／原文件正文 | 2026-10-14两张Safe图片的当前API及files.yande.re/sample JPEG均HTTP200，字节／完整解码／尺寸通过，见[新正文证据](docs/validation/sample-body-source-2026-10-14.json)；Sample JPEG限定保存已通过本机可见WebView四阶段（保存／重启核验／隔离损坏／缺失），见[应用证据](docs/validation/sample-download-ui-2026-10-14.json)。仅API匹配候选、8MiB、16k／64MP，下载共用预览网络预算，原图／实体输入／竞争仍未验；Linux进程内目录已补KDE合成选择响应三阶段，源站正文契约不因此扩大。2026-10-14专用JPEG已补3张Safe正文／完整解码及应用四阶段；新增JPEG／PNG原文件正样本、MD5正文核验与六阶段应用恢复；只接image路径的8MiB有界JPEG／PNG，更大原文件及持续竞争仍未验，不沿用旧超时为当前状态 | 未验证 |
| 自动API→网页故障恢复 | 列表／单图／补全逻辑有模拟；真实复验自动走API，不能说真实故障恢复已过 | 两路历史均受限，未解决 |
| 明确高清查看 | 2026-10-16现有Safe ID两张PNG、两张专用JPEG及一张原JPEG正文／解码／原MD5复验通过；Sample／专用JPEG／原JPEG／静态PNG原文件的可见查看／WebKit合成像素／返回取消通过，见[查看证据](docs/validation/viewer-variants-2026-10-16.json)。仅当前API token、8MiB／4096／16Mi像素、单高清租约，实际头部先约束尺寸；APNG拒绝，透明／16位PNG仅离线解码，更大图片／持续竞争／实体输入／最终显示未验 | 未验证 |
| 总分／尺寸／站点比例与部分排序 | 2026-10-11分别有目标部署专项；多数仅Safe、无用户标签短分页 | 未验证 |
| 热门24h／日／周／月 | 2026-10-12四种API及Rust读取通过；单批≤40、分级在Rust过滤，+09:00日历周期。入口／保存恢复及可见WebView自动冒烟通过；网页／实体输入等未验 | 未验证 |
| 随机／独立标签页 | 有上游／旧资料线索，无完整部署／应用验收 | 未验证 |
| 登录／稳定账号／安全存储 | 身份检查及真实拒绝／用户成功反馈已有；内存只读连接须身份／评分3样本／锚点通过。用户确认关闭重开、退出及当前Linux带会话进程重启后无会话、原账号重新认证恢复旧镜像；真实失效／双账号与平台安全存储未验，见镜像恢复批次 | 身份检查在请求前拒绝，通行候选不等于认证 |
| 既有收藏／个人评分读取 | 有界真实Provider／IPC／UI已接入，每次两页×24条评分3、Filtered／Limited、每页锚点复核；用户反馈48条／分页通过。前轮评分2、结束复核及6条网站包含对照保留；单图实验Provider／IPC／UI已有，仅评分3确认旧状态，其余保留；评分1／全量对应／完整分页／隐藏／删除、真实账号单图及后台验收仍缺，见镜像追加批次 | 同一离线基础不证明此站契约，生产未验证 |
| 写回／撤销／冲突恢复 | 未实现／未获真实操作验收；收藏评分耦合待部署确认 | 未验证 |

证据入口：[双路径](docs/validation/dual-path-2026-10-10.md)、[API v2](docs/validation/api-v2-2026-10-12.md)、[按ID网页](docs/validation/lookup-webpage-2026-10-12.md)、[标签网页](docs/validation/tag-webpage-2026-10-12.md)、[有限回退](docs/validation/tag-fallback-2026-10-12.md)、[真实IPC](docs/validation/desktop-metadata-2026-10-12.md)、[真实缓存](docs/validation/preview-cache-live-2026-10-12.md)、[Sample阻碍／写盘](docs/validation/download-writer-2026-10-12.md)。

## 已验证的查询语义

以下仅适用于记录所述yande.re部署、范围和日期。真实API／网页集合与顺序存在差异；不能推断逐页等价、完整稳定快照或全部分级组合可用。

| 项 | 当前语义与保护 | 证据 |
| --- | --- | --- |
| 搜索／分级／分页 | 最多2项字面包含／负号排除；分级独立生成，不接受标签框元语法注入；同查询固定读取路径，切换重开第一页 | [搜索](docs/validation/tag-search-2026-10-11.md) |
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

默认API优先；仅对已验证能力允许一次网页回退。列表路由允许access_restricted／endpoint_unavailable／unexpected_response／contract，补全另允许tag_contract；有效空结果、network／超时、限流、取消／繁忙等不借换路径重试。补全两路共用8秒总预算。错误码以源码为准，身份／登录失败不当匿名空结果。详见providers.rs、providers/tags.rs及对应记录。

HTML仅解析校验过的DOM／独立JSON；挑战／登录／布局变化／解析失败是错误。预览固定HTTPS域名／路径、禁重定向和任意URL／本地文件；凭据不送CDN。unknown分级不误归Safe，热门或混合结果也需执行全局分级。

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

用户2026-10-12报告正常浏览器手动Cloudflare验证后可用；本应用未复验。通行Cookie有期限，不代表已登录，也不保证Rust复用；按[会话候选方案](docs/KONACHAN_SESSION_PLAN.md)实验，不读日常浏览器凭据、不伪装指纹／代理轮换／自动解题，不引入常驻自动化浏览器。

账号必须确认稳定远端ID。部署评分范围、最高分与收藏耦合、集合完整性、网页CSRF／方法／回执逐站验证；旧帮助的+1／-1与上游0–3不能混用。操作持久化后同图串行／合并，超时先读回核验；账号切换暂停旧队列，远端缺项待核验，不删本地收藏／文件。真实写回须专门授权、记录并恢复原状态，当前仅[模拟](docs/validation/auth-simulation-2026-10-10.md)。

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
