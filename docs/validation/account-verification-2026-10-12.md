# 账号镜像单图核验与迟到回执保护

日期：2026-10-12。关联 M1-02、M4-02／05／06／07。代码来源：`db453a7` 加已有未提交开发及本轮改动；本轮仅离线业务验证，没有源站请求、凭据输入或源站写入。

## 产物与边界

- `011-mirror-revisions.sql` 为既有镜像增加修订号，保留旧评分、收藏和快照；集合更新与完整扫描缺项标记推进修订号。
- `storage/mirror.rs` 为已有镜像生成账号会话／图片／修订号／扫描ID绑定的核验许可。单图提交只更新个人状态，不创建新镜像、不删除记录、不改变公开元数据或本地收藏。扫描完成或暂停后可核验；新扫描即使未返回此图也使旧许可失效。
- `accounts.rs` 接收Provider规范化的 `VoteEvidence`，沿用已确认身份和站点评分契约，不接受IPC登录声明。每站一个网络槽、20秒总预算；切账号、退出、重新扫描会丢弃待完成Future，提交仍复核会话与持久许可。
- 权威确认零分／未收藏可解除待核验；未知、隐藏或缺收藏字段保留已知值并继续待核验。网络失败／超时保持原记录，可再次只读核验；重复许可和迟到回执拒绝提交。

本轮没有生产认证／集合Provider、单图HTTP路由、账号IPC／UI或安全存储，不把模拟评分范围当作目标站部署契约。真实账号成功检查仍待输入结果，下一步仍为成功身份与只读集合契约。

## 方法与实际验证

环境：本机Linux x86_64；项目专用Rust 1.99.0／Cargo环境、Node 26.11.1／npm 12.2.0，依赖沿用锁文件，没有安装依赖或修改宿主。测试使用自动清理的临时SQLite目录，不打开用户数据或旧试用快照。

~~~bash
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run check
npm run tauri -- build --no-bundle -- --locked --offline
~~~

新增5项存储测试与8项协调测试：010→011迁移保留旧镜像；权威零分保留快照／本地收藏；未知和部分状态保留；错误账号／站点／图片／评分契约拒绝；修订号与扫描换代防回放；切账号／退出／新扫描实际丢弃Future；站点间独立；同站并发槽；实例／重新登录／重启许可隔离；实际20秒超时释放Future和网络槽、恢复只读核验。

实际结果：268项Rust离线测试通过（213项单元、16项集合协调、9项身份模拟、30项查询契约），2项显式联网测试跳过；fmt、严格Clippy、Svelte类型检查均通过，普通Linux Release构建通过，产物为 `.tools/target/release/anime-wallpaper`。未新增前端行为或桌面交互验收。普通Release构建不证明真实登录、收藏读取、平台运行或迁移实机验收。没有提交、推送或发布。

## 有界单图读取实验追加批次

日期：2026-10-12；关联M0-06、M1-02、M4-02／05至07。复用已有工作区与工具链，无依赖或迁移变更。新增固定GET `/post.json` 的 `id:<图片ID> order:id_desc`、v2／include_tags／include_votes、page=1／limit=1读取；仅接受本次会话账号的已有镜像ID，不由IPC指定账号、URL或认证材料。每次目标读取后复核会话的既有评分3锚点，共两次串行请求，复用站点1额度／整次20秒预算、每响应256KiB上限及无重定向客户端。

“源站收藏（只读）”每行新增“核验评分（实验）”。只有目标单图返回当前会话评分3、结束锚点通过，才确认原镜像的评分3／收藏状态；较低评分仅展示观察值，缺评分映射或空图片列表均提交Unknown，保留既有评分、收藏及元数据并标记待核验。没有零分推断、取消源站收藏、本地记录删除或写回。账号切换、退出、取消、修订号与扫描竞争继续由既有协调层限制；前端忽略关闭／取消后的迟到报告，并在换账号、退出、重读或分级重置时清除报告。

### 匿名部署证据与限制

沙箱内curl因DNS失败（exit=6）未取得响应；通过工具审批在沙箱外用无凭据、无Cookie、无重定向、20秒／256KiB上限的curl串行复核两次。没有保存原始图片正文、账号身份、私人响应或响应头：

| 查询 | 实际响应 | 正文摘要SHA256 |
| --- | --- | --- |
| 既有公开Safe夹具图片ID1270237，精确单图 | HTTP200 application/json；2320字节；posts仅该ID，tags／votes对象，votes为空 | fc03331446a6377081232769bc5458a427a6f9620532091275c5e653ac225644 |
| JS安全ID上限9007199254740991，缺项负例 | HTTP200 application/json；33字节；posts与votes为空，tags对象 | e98d719858d31c93ffa31f668db6d53aba5a8623f8259e7ea474cf1272bb23c1 |

公开图也可无votes，因此“字段存在／空映射”不能证明认证或未评分；缺图不能区分隐藏、删除或缺项。当前[上游post控制器](https://raw.githubusercontent.com/moebooru/moebooru/master/app/controllers/post_controller.rb)的v2列表入口仍将include_votes传给batch_api_data；这是master旁证，不声明目标部署与其同版本。官方帮助及固定api_methods文件的本轮网页读取失败，旧固定版本证据仍见[身份检查](identity-check-2026-10-12.md)。尚无真实账号单图正向／失效、较低分取消收藏或零分契约；入口明确标实验，不扩大集合窗口或评分规范化范围。已知锚点变化也可能是可见性／评分变化，仍报未确认而非自动退出。

### 离线与界面方法

新增8项Rust测试：精确请求／ID与窗口边界、五类单图观察与结束复核、无效锚点／半途失败、镜像保留与评分3再确认、越界／错会话不请求、取消释放和扫描互斥、临时错误与明确认证拒绝、退出及换账号的迟到隔离。完整Rust离线316项通过（245库＋32集合＋9认证＋30查询，2联网ignored）；65项前端、6项验证工具及类型检查通过，fmt／最终包含测试夹具的全特性严格Clippy通过。

原生界面使用`smoke-test`专属构建，在全新`.tools/runtime/account-verification-ui-20261012-c`数据／配置／缓存目录运行；`smoke_account.rs`只在该测试构建／场景中返回合成账号DTO，`webview-account-verification-smoke.js`通过真实IPC驱动界面；普通Release不编译夹具和配置命令，不认证、不读取私人库或访问源站。场景覆盖四类结果、待核验／旧评分保留、错误原文不回显、取消及关闭后重开拒绝迟到报告、退出隐藏私有列表。合成DOM点击验证WebView行为，不能代替实体输入、真实账号HTTP或进程树性能。运行方式：

~~~bash
npm run tauri -- build --no-bundle --features smoke-test -- --locked --offline
python3 scripts/measure_identity.py --scenario account-verification --output .tools/runtime/account-verification-ui-20261012-c
# 界面检查后恢复普通Release供继续试用：
npm run tauri -- build --no-bundle -- --locked --offline
~~~

实际GUI结果：当批桌面前置为unlocked，脚本首尾`document.visibilityState=visible`，无超时、进程exit=0，回执stage=`account-verification-complete`／passed=true，见[界面回执](account-verification-ui-2026-10-12.json)。前两次a／b测试脚本分别超时／断言失败，根因为原生Tauri调用属性及内部对象只读，未能注入JS模拟；改为仅测试构建的Rust合成IPC夹具后c批通过，未改普通账号链路来迁就测试。三批专属日志／报告和测试目录保留供定位，本轮临时二进制副本已移除，非用户数据目录。

GUI后普通Linux Release恢复构建通过，`.tools/target/release/anime-wallpaper`不包含smoke-test账号夹具；没有重启既有用户会话。旧压缩快照没有新入口，继续试用使用仓库启动器与新普通Release。

保留旧普通试用快照及用户数据，没有源站写入、宿主环境变更、提交或推送。TODO大项继续未勾选；下轮使用本地会话入口补真实单图评分3与失效证据，再决定较低评分／零分的权威规范化和动态分页策略。
