# Konachan 浏览器授权与API会话方案

2026-12-08 持久加密会话与隐藏静默预热更新：针对“每次重开应用都要再次验证 Konachan 且难以保留登录态”的反馈，经用户明确授权并在 CachyOS／KDE（`ksecretd`）使用锁定加密版 Electron 43.8.6 完成两阶段跨进程实机验证：首次验证刷盘后 `webpage-profiles/konachan/Cookies` 仅含 1 条 CHIPS Partitioned Cookie（`plaintextNonEmptyRows: 0`、`encryptedPrefixes: {"v11": 1}`）；跨进程重启后全程隐藏窗口（`windowShown: false`）1.3s 内直通 `200 application/json`，隔离世界 `GET /post.json` 与负例 `POST /user/check.json` 均直接 `ready`。基于实测中非标准 `XDG_CURRENT_DESKTOP`（`KWin`）下同步 `safeStorage.getSelectedStorageBackend()` 误报 `basic_text` 而异步 `os_crypt_async` 实为 `v11` 的事实，生产门控（`desktop/session-policy.cjs`）改为先核验 `EnableCookieEncryption=enabled`，再经 `safeStorage.isAsyncEncryptionAvailable()` + `encryptStringAsync` 确认 `v11` 前缀并立即清零探针密文（`v10`、不可用或超时一律降级内存，恢复副本强制内存）。满足门控时，Konachan 默认启用 `webpage-profiles/konachan/` 持久 Session、验证通过与退出前刷盘；首次访问改为隐藏窗口单飞预热，仅在 `onHeadersReceived` 确认 `cf-mitigated: challenge` 或非 `200 application/json` 时显示该挑战窗口（不重复导航），有效期内重启实现零弹窗、钱包无感重认证。前端同步修复 Electron 默认勾选记住登录、Yande.re 启动不提前拉起 Konachan 窗口以及验证后跨站保留自动登录恢复。

当前状态（2026-12-23）：K已接同Session受限API浏览、凭据认证、系统钱包恢复、单图个人评分（4次互斥分桶查询，零额外公开 `/user.json` 请求）及普通详情星级写回；旧远程收藏镜像扫描命令、`AccountVote`/`SyncHistory` 与 `account-write` 特性已退役。普通源码和随包入口默认开放K评分，实际程序身份、只读开关与验证边界见[STATUS](../STATUS.md)，剩余工作见[TODO](../TODO.md#当前待办)。这不扩大真实账号写回测试授权。

1.0.5五项反馈追加：原有`/jpeg/`同Session隔离流上限按用户要求调整为20MiB；路由、Rust许可、声明大小、逐块限制、取消、超时及失败不换路保持。宿主验证与业务请求使用FrameApi统一递增编号，防止验证编号污染完成水位；以加载完成和停止加载事件去重核验。后续四项反馈修正了隐藏加载：业务API返回challenge以及带challenge暂停状态重新切站，均在请求归还后自动显示官网验证窗口；首次建立API环境同样在页面加载前显示，避免挑战等待人工而窗口隐藏。正常API响应不触发开窗；验证期间不重复导航，不对受限／限流错误自动重试。验证后的自动刷新已获上一轮用户确认，本轮自动开窗仍待新普通GUI。

1.0.5追加：普通详情与Y共用直接星级交互，后台复用有时限的详情观测、单次许可、持久队列和写后回读。官网验证只在新文档完成加载时最多四次通过原同Session固定只读API核验，成功后通知本地主界面刷新；记住账号重新认证并核对稳定ID，原Session可用时直接复用，不后台轮询、不读取DOM或导出Cookie。该行为的合成管道与浏览器界面检查已通过，真实验证后自动恢复尚待普通GUI，见[本轮记录](validation/ui-feedback-1.0.5-2026-11-05.json)。

下方按日期保留方案和实验过程；“普通入口仍关闭”“1／2分及普通GUI仍待验”等描述仅指对应阶段，不覆盖上述当前状态。旧宿主、兼容链和成功候选的保留要求已随退役及旧包清理完成而结束，历史证据仍保留。

## K写回受控准备（2026-11-05）

授权后的首轮已完成：Safe #410399真实0→3→0、两次权威回读confirmed、原状态已恢复、未决队列0，见[真实往返记录](validation/konachan-vote-api-roundtrip-2026-11-05.json)。以下实验范围与停止条件继续适用；1／2分及普通GUI仍待验。

普通入口仍关闭K写回。候选沿用现有账号审阅、持久队列、同图串行与权威回读，不新增HTTP或DOM业务链。固定`POST https://konachan.com/post/vote.json`，表单仅图片ID、目标分、已认证名称与派生认证秘密；派生秘密仅留同Session当前隔离世界，绑定稳定账号ID及认证代次，不跨IPC或落盘。导航、切账号与取消使宿主许可失效，换页丢失隔离世界后必须重新认证；失败不换传输路线。

候选依据为[上游vote动作](https://github.com/moebooru/moebooru/blob/master/app/controllers/post_controller.rb)、[评分模型](https://github.com/moebooru/moebooru/blob/master/app/models/post/vote_methods.rb)和[认证选择](https://github.com/moebooru/moebooru/blob/master/app/controllers/application_controller.rb)。目标站旧帮助页的±1文案不能替代当前部署0–3契约；现有只读凭据认证也不证明Cookie主体或写权限。上述候选须通过授权后的目标部署实验，不能据此开放普通写入。

首次真实实验须再次确认：用户在本机终端选择专用K测试账号和约定单图；仅Safe且权威评分0／未收藏时，执行0→3，成功回读后再3→0并核验恢复。受控二进制只接受约定图片与0／3，和普通debug二进制分开保存；1／2分仅有离线准备，后续另补部署证据。

入口为`scripts/run-konachan-account-probe.py --vote-post-id=<已确认ID> --approved-vote-test`，只有用户明确授权后才运行。凭据只从本机隐藏终端输入，经匿名管道送入同Session认证。临时业务数据与脱敏报告保留在`.tools/validation/konachan-vote-*/`，不清理未知队列；普通应用与钱包数据不参与实验。提交异常／超时／取消或回执不一致立即停止，不重发，也不盲目补偿；先读取同账号同图权威状态再决定恢复。若API无法恢复，提示用户在官网手动恢复原评分0，再由只读API核验。恢复未经核验不得记为通过。原值非0则在任何写入前停止。

2026-11-05追加：用户明确允许K系统钱包保存凭据，重启经同Session API重新认证。复用已核验的user/check认证与现有只读账号协调器，不再等待Cookie-only身份API作为该路线前置；浏览器仍仅内存，不保存Cookie。启动只尝试一次，遇验证后由用户显式恢复钱包登录；稳定ID须与保存值一致，写回保持关闭。职责与恢复机制见[架构](ARCHITECTURE.md#持久会话与账号生命周期)，实际验收见[状态](../STATUS.md)。下方11月4日的“API身份待验”等按历史轮次理解。

更新：2026-11-04。原session.fetch路线仍受挑战；原生文件实验保留成功基线。经用户明确例外，当前生产宿主已使用同Session主frame隔离世界的受限API流，接入列表／详情／补全，并通过4项有限真实读取；普通GUI搜索、预览、分页、补全、详情返回与历史同图重开已获确认，其余契约与API身份仍待验。完整职责见[架构](ARCHITECTURE.md#统一electron架构与剩余目标)，实施／验收只在[TODO](../TODO.md#当前待办)。原网页方案、120d586b等候选证据和停止条件保留在[历史原文](history/2026-11-03-api/KONACHAN_SESSION_PLAN.before-api.md.txt)，不再指导新业务开发。

## JPEG受限会话流（2026-11-04追加）

用户确认Sample／原图查看与原图下载／系统打开可用，原Rust JPEG请求则在正文前遇到challenge。重开的单次同Session原生头诊断返回200、identity及2,354,483字节；头成功不作为正文成功。用户随后明确允许仅对Rust当前许可的`konachan.com/jpeg/`地址扩展隔离fetch，最多8MiB且不超过声明大小，不读DOM／Cookie、不提供任意代理、失败不换路。

单次Safe #410399正文已通过：2,354,483字节、Rust完整JPEG解码3840×2160，1次API及1次媒体读取，无图片落盘。生产接线复用Resources与Downloads，隔离世界逐块读入、每次最多64KiB原始二进制经私有管道交Rust；取消／导航／关闭复用同Session生命周期、元数据共用每站2／全局4额度，清理确认前不归还。Rust复核固定地址、请求ID、偏移、声明大小及完整正文，保留既有图片解码与文件提交校验。Y、K Sample和原图沿原路径；不因JPEG流失败回退Rust HTTP。普通GUI验收与当前检查结果分别见[流式记录](validation/konachan-jpeg-session-stream-2026-11-04.json)。

## 账号认证API的最小实验（2026-11-04追加）

同Session固定`POST /user/check.json`的不存在账号／空密码负例已通过目标部署，响应明确unknown-user，不授予身份。复用既有FrameApi流与清理额度，16KiB／20秒，禁止查询参数、重定向及Rust／原生fetch降级。成功分支仅为专用临时诊断准备：本机终端隐藏输入、凭据匿名管道传输，无命令参数／环境／文件，隔离世界核对后只返回稳定身份，认证哈希／user_info不跨出；普通主界面没有注入单次凭据的回调，也不启用账号许可、持久恢复或收藏评分。用户已完成本机测试账号认证，脱敏结果sameSession=true／identityVerified=true／applicationLogin=false，退出0，临时Session已结束；不保存登录或自动重发。见[记录](validation/konachan-account-api-contract-2026-11-04.json)。此路线仍使用统一Electron的站点Session与私有profile目标，不改成Y的Rust HTTP密码传输或导出Cookie。

## 普通只读账号接线（2026-11-05）

选定固定命名GET读取，不以受限的post/vote作为登录前置或错误回退。凭据检查API确认稳定ID后，原AccountReader建立本次只读连接；K收藏由vote:3:名称定义，个人评分由4个互斥查询唯一命中并复读确认。公开资料只核对已认证名称未重用，不作为认证证据；私有account_read用途必须绑定同一Session、在导航／关闭／取消／切换后失效。Cookie主体、写权限和正常重启恢复并未由此证明，记住与写入保持关闭。普通worker固定独立副本并核验摘要，避免共享Cargo路径被全特性构建覆盖。用户已确认普通GUI登录、收藏和个人评分读取正常。退出后再连接遇到验证未完成，已在登录弹窗复用官网验证／允许重试，用户已确认重新连接正常、原收藏仍在。主界面当前b7b964c2与分层验证见[记录](validation/konachan-main-account-read-2026-11-04.json)。

## 当前生产读取：受限隔离API流

原生downloadURL能发送分区Cookie，但源站即使协商identity编码仍不声明长度，因此不把诊断用的进程文件限制带入日常应用。用户已明确允许独立隔离世界执行受限API fetch，仓库规则同步为该狭窄例外；不是失败后自动切换路线。

`desktop/frame-api.cjs`在同一授权窗口的1002世界执行固定可信函数，区别于官网主世界和旧DOM兼容1001。普通读取仅GET固定HTTPS站点的post.json／tag.json及参数白名单，浏览器原生fetch保持本站Cookie与顶层分区；不读取DOM／Cookie、不安装远端preload／本地业务IPC，不接受任意脚本／URL。未知长度及解压后的正文逐块进入固定缓冲，post上限2MiB、tag上限64KiB；20秒截止、拒绝重定向，完整UTF8／JSON返回Rust原解析链，零正文落盘。账号许可仍须独立契约。

公开投稿者K的`/user.json?name=…&limit=100`已通过目标Session唯一名称匹配，并接普通资料入口；用户已确认资料／投稿列表／返回正常。隔离世界与主进程均限制64KiB，复用Rust公开资料解析且不授予身份；失败不切网页。[追加契约及GUI反馈](validation/konachan-public-read-contracts-2026-11-04.json)保留有限样本范围。

精确标签类型仍仅供宿主诊断：目标字面name返回过其他名称，已修正为固定100项／64KiB候选内唯一同名匹配并实测通过，不为详情逐标签请求。后续单次`post.json?api_version=2&include_tags=1`的Safe元数据／类型已通过；普通列表、详情及历史重开源码复用该响应与原TagTypes解析，2MiB上限不变，不传include_votes或include_pools，普通刷新／翻页、标签类型及历史重开已获用户确认，见[v2记录](validation/konachan-api-typed-metadata-2026-11-04.json)。账号契约调查仍在原停止点，尚未找到可直接用于当前K Session的稳定身份契约，不能开放新账号API；证据、缺项和恢复条件见[源站审视](../SOURCE_ADAPTER_REVIEW.md#k账号api调查停止点2026-11-04)。

SessionApi保留每站2／全局4请求与实际清理后归还额度；导航、账号动作、关闭撤销旧请求。隔离世界记录有界、截止时间拒绝迟到启动，完成后的迟到取消不会留下无界墓碑。挑战／限流／非JSON暂停本站，主界面只能打开固定官网验证或显式允许重试；打开会刷新旧JSON页，兼容账号动作占用同窗口时拒绝干扰。Y业务继续原Rust API，不受K世界调度影响。

新宿主显式开启api_reads，K列表和详情按既有SearchSpec／ID编码JSON路由，补全复用原代次与解析协调器；旧偏好也走选定API，不发生错误回退。旧宿主和未替代K账号／公开投稿者等保留独立兼容，验收后再退役。用户已完成Safe两页各2条不重叠、ta补全8条及首项按ID匹配，4次API／0次业务网页请求；有限样本不外推所有查询、媒体或身份。普通候选入口及GUI步骤见[TRIAL](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#kapi读取候选2026-11-04)，完整检查与限制见[本轮记录](validation/konachan-api-production-read-2026-11-04.json)。下方按日期保留此前实验原范围。

## A1源码入口与只读验证

`desktop/session-api.cjs`从生产SessionProfiles取得会话，并核对授权窗口的`webContents.session`严格相同。只允许固定站点的`GET /post.json`与`GET /tag.json`及有界参数；不接收凭据、任意方法／头／URL。重定向在fetch层拒绝；20秒超时、2MiB正文、每站2个／全局4个请求有界。挑战、401／403／421／429和非JSON暂停本站，显式恢复后才可请求；取消、账号切换、撤权和关闭拒绝迟到结果。

2026-11-04补强取消背压：取消／超时立即结束调用方等待并中止底层，但底层fetch、读取及响应流清理结束前仍计入并发额度，重复请求ID拒绝重入；底层永久不结束时保持有界busy，不通过显式恢复重置额度或自动创建新传输器。正常收尾或清理报错后归还槽位，另一站仍有独立额度。超时在fetch拒绝和流读取路径均保持timeout分类。此为离线恢复修复，不改变API白名单或证明K源站通行；当前冻结候选不自动更新。

API复用原Rust反向请求协调器的编号、取消与站点／URL核对，使用独立`api_read / api_cancel / api_result`消息，JSON不伪装成DOM。内部`probe_session_api`仅固定请求Konachan公开列表1条，复用现有RawPost解析；不进入preload／主界面命令白名单，不授予账号／图片许可，不发写入。

先构建当前默认配置debug worker，再从项目根目录启动：

```bash
bash scripts/project-env.sh cargo build --locked --offline --manifest-path backend/Cargo.toml --bin desktop-worker
env -u ELECTRON_RUN_AS_NODE /usr/lib/electron43/electron scripts/konachan-session-api-probe.cjs
```

用户在官网窗口手动验证／登录，终端输入`probe`发起一次API并在结果后退出，`quit`直接退出；受限后不轮询API，不读取DOM／Cookie。`--once`仅试一次公开API，不先导航官网，不能作为浏览器授权证据。日志只含分类、计数、同Session布尔值和耗时，`identityVerified`始终为false。使用临时数据与内存Session，正常退出清理临时目录，不打开旧业务库或profile；异常终止可遗留本次`/tmp/animewallpaper-session-api-*`目录。该入口是诊断，不是日常候选。

本机工具运行在Electron沙箱初始化以`Operation not permitted`退出，没有发出目标请求；未关闭沙箱或扩大权限重试。用户随后在普通桌面运行，并确认同窗口已完成验证、登录且官网正常；探测结果为`sameSession:true / kind:challenge / count:null / elapsedMs:106 / identityVerified:false`。当前实验的授权后API通行失败，已停止同条件重复请求，不进入K业务迁移；源站拒绝原因未知，不改UA或改用页面脚本请求。Konachan帮助中的`/user.json`是公开用户查询，不能用其匹配结果证明当前Session账号；身份／评分API仍需独立核验。

## 2026-11-04：人工验证入口最小对照

触发：此前在`/user/home`完成人工验证／登录后，同Session的固定`/post.json?page=1&limit=1`仍返回challenge。现有证据只证明主页授权后该API请求未通行，尚无针对API地址本身的人工验证记录；不推断拒绝原因。

最小实验只改变人工验证窗口的初始地址：诊断增加`--api-page`，直接打开上述固定API地址，让用户自行处理官网挑战，再显式输入`probe`。生产Session.fetch、固定Rust命令及RawPost校验不变，无页面正文读取、脚本注入、Cookie导出、UA／请求头伪装或沙箱放宽。该API地址仅在诊断显式选项下允许原址导航／重定向；普通窗口继续拒绝，DOM快照也拒绝该地址。`--api-page`不能组合`--once`跳过人工步骤。

每次诊断最多执行一次worker API探测，结果分类、数量、同Session及目标类别输出后退出；失败不自动重试。人工窗口导航失败也退出。若仍challenge或无合法JSON，停止该方案并保留受阻；不恢复DOM业务、不开放K能力或身份许可。成功也仅证明固定匿名单条列表，后续逐能力核验。

实际结果：用户确认固定API窗口已通过验证并显示JSON文本，随后一次生产传输仍返回`sameSession:true / authorizationTarget:api / kind:challenge / count:null / elapsedMs:62 / identityVerified:false`，诊断正常退出。未读取页面正文，未取得Rust可校验JSON；该最小对照失败，已停止重复请求。具体原因未确定，不能将页面显示JSON当作Session.fetch通行。完整检查与范围见[对照记录](validation/konachan-api-authorization-2026-11-04.json)。

```bash
env -u ELECTRON_RUN_AS_NODE /usr/lib/electron43/electron scripts/konachan-session-api-probe.cjs --api-page
```

适用API格式线索来自[Konachan官方帮助](https://konachan.com/help/api)；[Electron导航事件文档](https://www.electronjs.org/docs/latest/api/web-contents#event-will-navigate)区分程序发起的loadURL与页面导航，因此显式保持固定目标的页面导航边界，不能仅依赖初始loadURL。实际同Session与源站返回仍以本机实验为准。

## 2026-11-04：本机原生传输对照

为区分宿主基础配置与K部署拒绝，新增`scripts/session-api-transport-probe.cjs`。它复用生产SessionProfiles，使用独立临时profile，分别在K、Y与临时默认Session的沙箱窗口加载固定loopback页面，由本机服务器设置合成HttpOnly Lax／Strict Cookie，再使用与生产相同的fetch请求选项。仅输出Cookie匹配／隔离、窗口与fetch默认UA一致性及重定向拒绝布尔值；不读取已有profile、真实Cookie、DOM或官网正文，不请求源站。诊断网络钩子收紧为本次loopback origin，不改变生产白名单。正常退出清理本次临时目录，强杀可能遗留`/tmp/animewallpaper-transport-local-*`。

```bash
env -u ELECTRON_RUN_AS_NODE /usr/lib/electron43/electron scripts/session-api-transport-probe.cjs
```

用户在Electron43.8.6桌面执行：三个Session的Lax、Strict、隔离及UA一致性全部为true；窗口与生产选择器同实例，重定向拒绝且目标未收到请求。说明本机合成样本未复现跨Session Cookie／默认UA差异，不能外推K真实Cookie、站点策略或账号权限。结果输出后用户终端另有GLib断言，退出码及根因未确认，不计无错误退出。工具沙箱仍在初始化阶段报Operation not permitted，未改沙箱或扩大权限。

核对锁定版本[Session实现](https://github.com/electron/electron/blob/v43.8.6/lib/browser/api/session.ts)与[fetch实现](https://github.com/electron/electron/blob/v43.8.6/lib/browser/api/net-fetch.ts)：传递当前Session及credentials给网络层，与本次合成实验一致。旧版本的[Cookie问题报告](https://github.com/electron/electron/issues/44456)未提供复现且已关闭，不能认作本次原因。[K官方帮助](https://konachan.com/help/api)未提供本次可用的新挑战放行依据；[Cloudflare说明](https://developers.cloudflare.com/cloudflare-challenges/concepts/clearance/)也不保证单次页面通行后所有API请求持续通行，不能据此确定K规则。没有新合法通行条件，停止重复K请求；详细边界见[本机证据](validation/desktop-session-transport-local-2026-11-04.json)。

## 2026-11-04：Partitioned Cookie差异与原生主frame实验

用户要求延后Y下载取消／重试，优先跑通K。进一步核查[Cloudflare官方说明](https://developers.cloudflare.com/waf/troubleshooting/samesite-cookie-interaction/)发现，通行Cookie带`SameSite=None; Secure; Partitioned`，此前Lax／Strict样本未覆盖这一维度。该资料说明一般机制，不代表已检查K真实Cookie或确定K拒绝原因。

本机诊断增加`--chips`，通过第二次原生导航检查合成Cookie是否真正发送，使用普通Secure Cookie作对照。用户在43.8.6执行，K／Y／默认三组均为：Partitioned窗口发送true、fetch发送false，普通Secure两边均true。随后`--chips --chips-download`在相同临时窗口用`webContents.downloadURL`请求本机两字节JSON，仍沿用默认拒绝下载，事件中取消、不落盘；三组Partitioned原生请求均true。两次都未请求源站。此前“基础传输通过”的结论仅适用非Partitioned样本，不能扩大到所有Cookie。

锁定版本[URL loader源码](https://github.com/electron/electron/blob/v43.8.6/shell/common/api/electron_api_url_loader.cc)设置site_for_cookies及可选request_initiator，但未在初始请求中设置顶层isolation_info；[原生下载实现](https://github.com/electron/electron/blob/v43.8.6/shell/browser/api/electron_api_web_contents.cc)调用CreateDownloadForWebContentsMainFrame。此为选择差异实验的依据，不以静态代码推断K通行。

下一步诊断使用`--api-page --native-headers`：用户在固定API页面完成官网验证，等待加载结束，输入`probe`后只调用一次同窗口的原生downloadURL。临时Session的onHeadersReceived仅匹配固定单条API，分类状态与JSON MIME后立即取消，下载默认拒绝仍保留；不跟随重定向、不读取正文／Cookie／DOM、不添加UA／Origin等头、不创建Rust worker或赋予账号许可。结果为`json_headers`也只表示响应头，不是RawPost契约通过，不能开放业务。20秒超时，失败退出，不自动重试。

```bash
env -u ELECTRON_RUN_AS_NODE /usr/lib/electron43/electron scripts/session-api-transport-probe.cjs --chips --chips-download
env -u ELECTRON_RUN_AS_NODE /usr/lib/electron43/electron scripts/konachan-session-api-probe.cjs --api-page --native-headers
```

用户已完成K原生响应头实验：同Session、固定API、200、JSON MIME，261ms；声明长度缺失，正文未读。该结果只覆盖响应头，原fetch受挑战证据保留，K真实Cookie与CHIPS的因果关系仍未直接核验。

后续正文探测由`python3 scripts/run-konachan-api-body-probe.py`启动独立Linux诊断：官网验证及字体初始化阶段不设置文件限制；输入probe后，正文请求前用Python prlimit只对本次诊断主进程临时设置8MiB文件软上限，硬上限不变，并核对实际/proc/self/limits；下载实际终结后恢复原限制，清理失败也执行恢复。不修改宿主shell、其他应用或系统配置。固定公开单条API沿同窗口原生下载进入本次私有临时目录，更新事件超过2MiB主动取消，完成后再以NOFOLLOW文件句柄、大小／完整读取／UTF8／JSON数组核验；完整正文仅通过既有api_result交给Rust RawPost解析，输出计数与字节数，不输出作品／账号或正文。未知长度／压缩响应的临时文件仍有8MiB内核执行上限，解析始终最多2MiB，触及上限可能中断诊断主进程，不能当作业务失败恢复已通过。初版过滤器误拦授权导航及启动期文件限制导致字体服务崩溃两项已记录并定向修复；不把修复前的普通离线通过当作原生通过。

共享configureSession的下载守卫默认仍拒绝，只有独立诊断显式配置的宿主函数能接收同窗口、单跳、固定URL、JSON MIME且已有合法响应头的唯一DownloadItem；普通生产调用未配置，不开放原生业务传输。所有实验保留原普通候选和成功基线，不为本轮重建普通Release。正文及Rust验证结果见[本轮证据](validation/konachan-partitioned-api-2026-11-04.json)。

修复后用户完成官网验证并输入probe，实际结果为`ready / count:1 / bytes:1849 / elapsedMs:277 / bodyRead:true / identityVerified:false`，完整JSON已通过现有Rust Provider解析。此为固定公开单条列表成功基线，不包含分页、详情、补全、账号、媒体或普通UI迁移。GLib退出断言仍出现，退出码未独立取得；不把业务成功写成无错误退出。下一步评估可用于日常的有界原生传输并核验必要读取契约，诊断期间的主进程文件限制不直接移入日常应用。

## 选定方案

- 继续使用统一Electron。通过现有按站Session选择器创建Konachan隔离会话；验证／登录BrowserWindow与API传输取得同一个Session实例，不另造同名但实际不同的会话。主UI、yande.re、生产／试用和恢复副本均隔离。
- 用户在官网窗口手动处理挑战与登录；远端Node关闭、contextIsolation和sandbox开启，无本地preload／业务桥接；窗口导航、权限、弹窗及下载仍受限。不操作验证码，不导出Cookie，不改UA／关闭沙箱或引入CDP。
- 原session.fetch固定站点API路线保留失败基线，不继续重复请求；生产选定上方用户明确授权的隔离流式路线。Rust保留API语义、业务校验与结果解析；BrowserWindow负责官网授权及受限API上下文，业务数据不依赖HTML、DOM提取或控件点击。
- 不用Node普通fetch、Rust客户端或默认net.fetch冒充浏览器Session。隔离API仅执行固定传输，不接任意页面函数／脚本或DOM；任何传输失败均分类／暂停／显式恢复，不自动换回其他路线。
- Session持久化沿用现有安全门控及用户记住选择；不能仅添加persist:前缀就宣称加密、身份恢复或长期通行。当前源码仍内存，安全门控不因新路线解除。

## 验证与恢复约束

最小实验先只读：固定小批列表API验证JSON与本站身份语义，分别确认挑战通行、账号认证及权限。公开JSON成功不代表登录，Cookie存在不代表API可用；无身份API契约时记录缺口，不以账号DOM充当迁移完成。真正写回需专门授权、持久化目标与原值恢复。

普通API采用有界响应／并发／超时；验证等待单独建模。401、403、429、HTML挑战、网络失败与解析失败不得变成空结果。重复受限停止自动请求，保留本地镜像／缓存；用户完成验证后显式重试只读请求。未决写入先核验，不能因重新授权自动重发。

取消销毁在途请求并拒绝迟到回执，保留合法会话；退出账号先持久撤权再清本站状态，失败保持阻断，正常关闭不等于退出。登录／切换与请求绑定代次，另一站不阻塞。媒体按变体与域名单独验收，API通过不代表JPEG／原图可读；如需同Session媒体流，仍由Rust管理许可、缓存与落盘。

## 官方依据与证据边界

Electron官方[Session.fetch](https://www.electronjs.org/docs/latest/api/session#sesfetchinput-init)说明其使用Chromium网络栈；[net.fetch](https://www.electronjs.org/docs/latest/api/net#netfetchinput-init)默认使用默认Session。实施时还须核对项目锁定43.8.6接口与实际运行行为，而非只依赖latest文档。

[Session分区](https://www.electronjs.org/docs/latest/api/session#sessionfrompartitionpartition-options)支持复用及持久分区，这不是Cloudflare放行或安全落盘保证。[Konachan API帮助](https://konachan.com/help/api)提供JSON／XML业务接口线索，本轮仅阅读公开说明，未验证浏览器Cookie对API身份、CSRF或评分写入的实际权限。yande.re的公开帮助页本轮读取失败，不能据此否定既有API或套用K契约。

方案验收使用新统一程序的实际Session与普通GUI；工具网页、离线替身、旧DOM样本和旧K单图证据均不能代替。旧成功候选的证据保留原范围，二进制已按后续用户要求清理；不要求继续旧网页性能优化或长期采样。
