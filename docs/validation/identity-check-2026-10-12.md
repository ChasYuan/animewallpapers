# 安全本地输入与身份检查实验：2026-10-12

关联：M0-03／06、M4-01／06。来源为`codex/prototype-progress`、HEAD `db453a7`与未提交工作区；保留此前热门与账号镜像改动，没有提交、推送或发布。

## 交付与边界

新增本地Tauri“账号身份检查（实验）”弹窗、Rust身份检查Provider与取消协调。此次交付是安全输入与部署拒绝契约，**不是生产登录／会话或收藏读取**；即使实验成功响应符合结构，DTO也固定`applicationLogin=false`，不调用AuthSessions、不生成镜像许可、不存派生哈希。下一步仍需真实账号成功路径、会话与集合契约。

- 密码使用非响应式password输入，autocomplete关闭；提交后立即清空DOM，取消／关闭／销毁／站点切换也清空。不写localStorage、设置、SQLite、导出或应用日志，不回显远端原文或异常message；输入仅在本地IPC与固定HTTPS表单传递。不要在聊天、命令参数或环境变量中传入真实凭据。
- Rust输入禁止未知字段，不接受URL、Cookie、记住登录或身份声明；账号≤128字节、密码≤1024字节，空值／控制字符账号／NUL密码拒绝。Konachan在发请求前返回auth_unverified，不沿用yande.re契约。
- 请求仅为POST `https://yande.re/user/check.json`，参数表单编码、URL无凭据；独立无Cookie jar客户端，禁止重定向，无CDN、网页回退、认证自动重试或收藏／评分写入。身份检查不依赖匿名浏览的数据模式，只有点击提交才发请求。
- 每站最多一个进行中的检查，连接8秒、整个检查20秒、响应≤16KiB；按递增代次取消，预先取消的请求不poll网络Future，旧取消不影响新请求。关闭、取消、重试后旧响应不得更新界面；站点分别隔离。这些是实现保护值，未冻结性能预算。
- 密码／派生哈希类型无Serialize／Clone、Debug固定脱敏。输入密码在构建请求后zeroize，响应缓冲区预分配16KiB并在成功／失败／取消时zeroize，解析出的派生哈希随作用域销毁。新增直接依赖zeroize 1.9.1，复用Cargo锁与缓存中已有版本，未安装共享或系统依赖。
- WebView、IPC与HTTP库会产生受管理的内存副本；DOM清空和Rust自有缓冲区zeroize不构成全进程内存清除保证。不保存凭据也不等于平台安全存储已验证，当前没有“记住登录”。

## 目标部署与来源

2026-10-12通过获批HTTPS请求，不跟随重定向，不发送真实凭据。网页读取工具无法取得官方帮助／固定源码，使用有界本机只读请求补证。部署GET无密码检查返回404；改用上游明确的POST后，不存在账号且不带密码的负例返回HTTP200、application/json、103字节。正文SHA256为`e7b229489bb08fafa52a57ee5a5304157b491e067234579f67d801061b42afb4`。

规范化负例字段：`success=true`、`response=unknown-user`、`exists=false`，没有id。说明**HTTP200／success=true不能证明密码通过**；这里只核实不存在账号分支，不推断真实成功／错误密码／锁定／失效行为。

固定[上游user控制器](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/controllers/user_controller.rb)提供success／unknown-user／wrong-password与id／name／pass_hash字段线索（SHA256 `37b283d7b5ec7811875f448a89ff66acba6ccf56d45b1a114fe28b111b238467`）；[路由](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/config/routes.rb)明确user/check为POST（SHA256 `b42ab5d0c048a082c42cf4c26347d4f754775aca62d0d4d5a0e443cd84b32ae4`）；[user模型](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/user.rb)的sha1方法为SHA1十六进制（SHA256 `8007b6cc21fcc8323f5c9cae0a0d31c15a8326e3ff71aff9dac840580108a25c`）。不将上游旁证提升为目标部署成功契约，未保存含会话字段的原始页面或认证响应。

实验解析器要求明确response=success、success=true、exists=true、正且JS安全的id、与输入精确匹配的name、40位十六进制pass_hash；缺失、类型错误、重复字段、非JSON／挑战／重定向、超量或身份矛盾均拒绝。仅返回站点、公开ID／名称和applicationLogin=false；不把响应哈希作为后续认证凭据。

## 实际验证

本机Linux x86_64、项目Node26.11.1／Rust1.99.0，复用node_modules与.tools专属环境。未改变宿主组件、共享工具链、显示模式、锁屏或用户数据。桌面沙箱初查unknown；沙箱外只读复查unlocked。

~~~bash
npm run check
npm run test:account-check
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml deployed_missing_user_is_rejected_by_rust_transport -- --ignored
npm run tauri -- build --no-bundle -- --locked --offline --features smoke-test
python3 scripts/measure_identity.py --output .tools/runtime/identity-check-2026-10-12-run1
npm run tauri -- build --no-bundle -- --locked --offline
git diff --check
~~~

类型检查0错误／0警告，严格Clippy与Rust格式通过。255项Rust离线测试通过（208项库＋8项集合＋9项认证模拟＋30项查询）；两项联网测试默认ignored，单独显式运行新增身份负例通过，未重复热门联网测试。11项新增离线测试覆盖通用success不能认证、公开字段／缺证／错身份、HTML／坏JSON／重复字段／超量、输入上限／跨站、脱敏、固定URL／表单注入、未知IPC字段、预取消／旧取消／重复代次、Future释放及单站并发。正向成功结构仅人工构造，不是真实账号。

前端新增3项错误白名单／代次测试通过；已有8组共62项前端与12项性能／验证脚本全部通过。测量脚本Python语法通过，未将这些工具测试当性能验收。

收尾检查：70份非reference Markdown的415个本地文件链接全部存在；TODO保留39个唯一任务ID。测试脚本JS语法／Git差异空白检查通过，普通Release不含身份检查smoke脚本。

原生测试WebView在visible窗口使用不存在账号与人工占位密码完成真实HTTP拒绝、提交后DOM清空、取消、关闭重开不恢复密码／账号输入／错误、Konachan UI禁止与IPC前置拒绝、切回后重试。回执见[JSON](identity-ui-2026-10-12.json)。测试使用.tools/runtime/identity-check-2026-10-12-run1专属XDG目录，无日常库；测试进程树结束，二进制副本／脱敏日志与独立库保留用于追溯。只有自动DOM事件证据，没有实体键盘／触控板、成功账号或性能结论。

最终已恢复普通Release `.tools/target/release/anime-wallpaper`，SHA256 `7054782888027654f12bcb4968887023e86d2a00b3ec4f1fcbd42a4d5e492893`；测试smoke二进制仍仅在忽略目录。旧压缩试用快照、试用用户数据没有更新。

## 剩余与接续

在当前普通Release点击右上角账号图标，可在本地输入授权测试账号检查身份；不要把凭据发送给聊天。仍需脱敏核验真实success／wrong-password、用户名规范化、稳定身份、凭据失效与站点作用域，然后才能接生产会话与既有镜像。平台安全存储、真实集合／个人评分／分页／隐藏项／缺项权威核验与有限UI仍缺，收藏读取和写回未开放。真实写回继续要求专门账号与可恢复记录授权，当前没有任何收藏／评分操作。

## 本地成功身份与有限收藏只读检查：追加批次

2026-10-12用户同意使用测试账号，在本轮启动的普通Release本地窗口输入，并报告“检查通过”。这属于用户操作／结果反馈：当前严格解析器已通过成功结构与名称匹配；没有采集原始认证响应、账号名称、ID、Cookie、密码或派生哈希。不是机器收集的身份回执，也不补齐错误密码、名称规范化、重复身份／失效或完整生产会话验收。

据此新增同一账号窗口中的“检查范围 → 检查收藏只读（实验）”。重新检查身份后，最多读取两个页面、每页3条最高个人评分候选；不产生源站收藏／评分写入、不导入镜像、不加载图片、不创建应用登录。每次提交都需重新本地输入；密码提交后清空，关闭／取消丢弃整个Future，操作结束释放临时会话。

### 来源、认证与读取边界

固定Moebooru提交仍为`9b008e51df05449e5fbacc003b5a48c353f2d02e`，本轮通过GitHub只读连接重新核对：

- [user控制器](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/controllers/user_controller.rb)：成功检查调用`save_cookies`，将稳定用户ID写入服务端会话。
- [应用控制器](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/controllers/application_controller.rb)：`login`／`password_hash`可规范化当前用户，认证失败可能退回匿名，因此必须另外核对个人评分证据。
- [post控制器](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/controllers/post_controller.rb)、[API模型](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/api_methods.rb)：v2列表`include_votes=1`附加当前会话的图片ID→个人评分映射；公开列表成功不证明会话身份。
- [查询解析](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/tag/parse_methods.rb)、[SQL生成](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/sql_methods.rb)：`vote:3:规范名称`按用户个人评分选择；API默认按图片ID递减。这是部署检查的候选依据，不能据上游宣称目标完整收藏语义已验。

本轮匿名有界HTTP复核`post.json?api_version=2&include_tags=1&include_votes=1`加不存在账号候选、limit=3、page=1：HTTP200／33字节，顶层`posts`数组、`tags`对象、`votes`对象。不存在账号的POST检查仍HTTP200／103字节，未返回Set-Cookie。仅输出字段类型／Cookie名称与属性名，不输出或保存值；没有真实凭据或账号数据进入命令。该空集合负例不能证明目标部署成功会话或实际集合读取。

首次Cookie候选实现由用户本地检查反馈“身份通过，但未取得符合范围的临时会话；收藏认证仍未确认”，检查在读取前停止。没有采集响应头，不能判断Cookie缺失还是名称／安全属性不同；没有放宽Cookie范围，也没有据此宣称账号不可用。

随后匿名核验固定`GET /post.json`表单正文中的不存在标签、page=1、limit=3、v2／include_tags／include_votes参数：HTTP200／33字节、posts为空、tags／votes为对象。参数只在正文中，该结果证明本次部署解析GET表单正文；普通默认列表不会得到这一结构与空结果。

最终采用API认证材料：仅在同一次有限操作中保留成功身份响应的40位派生哈希，把`login`／`password_hash`通过form正文发送到固定HTTPS `GET /post.json`，URL仅带公开读取参数；不使用Cookie、自动Cookie jar、Authorization、重定向或CDN请求。账号ID／名称与材料绑定、跨站或身份不符在网络前拒绝。派生哈希不返回IPC、不持久存储、不输出日志或错误原文；身份检查单独模式仍立即丢弃材料。原Cookie候选代码／直接依赖已移除，没有新增最终依赖或宿主安装。GET正文在其他HTTP中间层的兼容性仍需部署验证，不回退为带凭据URL或写接口。

身份与集合检查共用每站1请求额度和整次20秒预算。身份正文仍≤16KiB，集合每页≤256KiB；解析前后校验posts／tags／votes、页大小、JS安全ID、元数据／受控预览URL、个人评分必须逐项为3、页内及跨页严格ID递减。重复评分键、缺评分、错误结构、半页失败或超量均显示错误，不回传已读半份成功。只返回有限页条数／样本数及校验标志；没有样本时明确不能确认会话或空收藏，两页成功不代表动态分页无漏项、隐藏／删除图片或集合完整性。

Rust自有派生哈希／响应缓冲区使用Zeroizing，Debug脱敏；HTTP／IPC／WebView库的内部副本不构成全进程内存清除保证。没有平台安全存储、生产登录或持久认证材料。

### 本轮实际检查

- 5项新增离线契约测试、290项完整Rust离线通过（219库＋32集合＋9认证＋30查询；2项联网仍ignored），Rust格式与严格Clippy通过。新增测试覆盖认证材料脱敏／正文及固定读取路径、账号／站点绑定／名称注入、评分映射／重复键／错页／超量与元数据反例；原身份检查取消／并发／迟到测试同样通过。
- 类型检查0错误／0警告，9组前端共65项通过；性能与验证工具12项通过，这些不是应用性能测量。
- `npm run tauri -- build --no-bundle -- --locked --offline`普通Linux Release通过；未启用smoke-test。隔离测试目录为`.tools/runtime/account-live-check-2026-10-12/`，不访问日常浏览器凭据／用户运行库，原试用快照未覆盖。
- 新版本地收藏检查由用户实际输入并反馈：样本数6，每页3／3；全部返回当前会话个人评分3，第二页非空且跨页图片ID严格递减。根据最终解析器行为，这次通过了API认证材料正文复用、有限最高评分查询与两页读取校验。证据是用户本地操作／界面反馈，没有采集机器回执或私人原始响应。未据此标记生产收藏读取完成；没有提交／推送、源站写回、宿主依赖或显示配置变更。

后续先验证网站既有收藏与最高个人评分的实际对应、其他个人评分、同账号重复检查／失效及更完整分页／隐藏／删除边界，再把仅内存生产会话与已有扫描／镜像接通。当前最多六条样本不能证明完整集合或缺项权威性；不会根据这些实验结果删除本地镜像。平台安全存储、Konachan和源站写回仍未验收。

## 评分与集合语义：追加批次

2026-10-12继续M0-03／06、M4-01／02的只读主线，新增“检查评分与收藏查询（实验）”。已有两页检查保留，扩展模式仍先检查真实身份、操作内复用派生认证材料且固定applicationLogin=false，不接AuthSessions或镜像，不执行写入。

### 网站入口与旧查询的区别

本轮通过GitHub只读连接核对同一固定上游提交：

- [user/show页面](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/views/user/show.html.erb)的收藏标题指向`vote:3:账号 order:vote`；[user模型](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/user.rb)的近期收藏与计数也来自个人评分3。
- [SQL查询生成](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/sql_methods.rb)的`fav:账号`另连接favorites表；它不是前述网站入口。窗口明确显示“旧fav”，结果不同不解释为网站收藏变化或评分3无效。
- [查询解析](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/tag/parse_methods.rb)支持评分、fav、ID及排序令牌；SQL中有id_desc顺序。上游旁证仍不能代替目标部署及用户网站对照。

匿名、无凭据、不跟随重定向的有界GET分别使用不存在账号的旧fav、评分1、评分2及ID＋评分3查询，显式`order:id_desc`，v2／include_tags／include_votes、limit=3、page=1。四个请求均HTTP200、application/json、33字节，posts与votes为空、tags为对象。这只是空查询结构负例，不证明评分范围、收藏对应、会话或隐藏项。

### 扩展模式的约束

最多7次串行列表请求：评分3最多两页、旧fav最多两页、评分1与2各一页、结束时一个锚点。每页最多3条／256KiB，沿用整次20秒与每站1额度，短页停止本查询。显式ID递减，页内／跨页重复、超量、结构异常或元数据错误拒绝；任一请求失败停止，不返回半份成功、不自动重试。

评分查询必须逐图返回同分的当前会话votes。旧fav不预设耦合，允许没有该图的个人评分，只统计无证据／1／2／3条数；映射包含其他图、0、负值或大于3仍拒绝。对照结果只表示两种有限样本与页大小是否一致，不证明完整集合或动态分页无遗漏。

结束复核优先重读第一条评分3样本；没有时使用评分1／2的首个样本。请求ID＋原评分，必须仍返回同图同分的当前会话证据。空页／缺评分／换图／评分改变拒绝本次结果；错误不区分认证失效与图片／评分可见性变化，不自动退出或重试。所有评分查询均空时不构造锚点，明确“结束时会话未确认”，空响应不当空收藏验收。

IPC只返回统计与最多6个评分3样本图片ID，ID只供本地与网站对照；没有私人响应文件、图片资源注册或凭据输出。网站收藏常按投票时间排序，检查按图片ID排序，不能要求网站首六张与检查首六张相同。前端切换范围／站点、提交／取消／关闭仍清空密码，代次与取消共用原链路。

### 实际检查与待验证

本机项目既有隔离工具链下，6项新增离线测试与296项完整Rust离线通过（225库＋32集合＋9认证＋30查询，2项联网默认ignored）；新增覆盖所有查询的固定读取／参数上限、旧fav未知与不同评分、确切个人评分／锚点、最多7次串行请求、空集合不认证、每一步失败及旧两页模式兼容。Rust格式、严格Clippy、类型检查0错误／0警告、9组前端65项通过。工具脚本未修改，12项此前结果不计为本轮新执行。

`npm run tauri -- build --no-bundle -- --locked --offline`普通Linux Release通过，未启用smoke-test。桌面沙箱内初查unknown，沙箱外只读复查unlocked，复用同一`.tools/runtime/account-live-check-2026-10-12/`专属XDG目录启动，原用户库／试用快照没有覆盖。

用户在新版窗口本地输入并反馈：评分3样本6条、两页3／3，个人评分与递减分页通过；旧fav第一页0条；评分1／2样本0／3；结束时一个评分3样本复核通过。因此新增评分2当前会话的3条正向读取及结束锚点证据，评分1空页仍不能证明该范围成功。旧fav与最高评分有限样本不同，不据此推断网站收藏消失。证据仍是用户本地界面反馈，没有采集凭据／账号身份或私人原始响应；不把反馈中的具体图片ID抄入仓库。用户随后在网站本地人工对照并反馈这6个最高评分样本都属于该账号收藏；这是有限样本的包含关系，不证明所有评分3与收藏双向等价、评分1／2是否不属于收藏或集合完整性。

完整集合、动态分页／隐藏／删除、稳定身份／错密码／失效、安全存储、生产会话／镜像及写回仍缺。结束复核通过不等于真实凭据失效／过期场景验收。没有新增依赖／迁移、提交／推送、宿主环境修改或源站写入。
