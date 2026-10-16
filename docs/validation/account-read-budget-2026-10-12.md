# 账号分页读取预算与恢复：2026-10-12

关联：M1-03、M4-02／05至07。代码来源：`codex/prototype-progress`、HEAD `db453a7`与未提交工作区；保留原热门、身份检查、镜像及单图核验改动。本轮只修改读取协调、对应测试与接续文档。

## 问题与交付

`AccountCollections::read_page`原来直接等待Provider Future，没有协调层超时或并发限制；`read_verification`单独使用核验额度。新增重复分页回归测试在修复前触发“重复页请求不应启动网络”的panic，证实同站第二个请求会被poll。

在[accounts.rs](../../src-tauri/src/accounts.rs)将分页与单图核验统一到每站一个读取额度、单请求20秒网络预算。两站额度独立；同站超限返回`collection_busy`，不poll响应Future，也不暂停正在进行或刚替换的扫描。取消信号与许可失效不提前释放额度；持有额度的调用退出、提交／暂停收尾完成后才可启动下一请求，没有自动排队或重试。

分页超时返回`network`，丢弃未完成响应并暂停当前扫描。已提交页、镜像、收藏／个人评分与游标保留，不把未读取部分标为缺项。暂停后的旧扫描许可无法再次发请求；新刷新从第一页重扫，完整扫描结束后才按既有规则标缺项待核验。旧任务退出的错误收尾不能暂停新扫描。

外部调用者直接丢弃读取Future时，响应Future和额度也释放；尚未提交的页没有入库，原扫描可重试。此类丢弃不会自动执行异步暂停，退出、切账号或主动暂停仍通过现有协调方法完成，重启由存储恢复逻辑暂停扫描。

20秒只包围响应Future，不包含SQLite前置检查／提交／暂停排队时间；额度从网络开始前持有至提交／暂停收尾结束。它是实现上限，不是已冻结的性能预算。尚无生产账号Provider，本轮不改变真实站点能力或认证契约，不开放账号收藏IPC／UI。

## 实际验证

本机Linux x86_64，复用Node26.11.1／npm12.2.0、项目Rust1.99.0与`node_modules`／`.tools`专属环境。测试只使用临时目录与规范化Provider替身，不请求源站、不读取凭据、不改日常数据库或试用快照，测试目录按既有RAII清理。

~~~bash
# 修复前：该回归测试按预期失败，第二个Future被poll
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --test account_collections parallel_pages_are_rejected_without_polling_or_pausing_and_sites_are_independent
# 修复后：对应测试组与全量检查
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --test account_collections
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run check
npm run tauri -- build --no-bundle -- --locked --offline
git diff --check
~~~

[account_collections.rs](../../src-tauri/tests/account_collections.rs)新增5项故障测试，21项协调测试全部通过，组耗时约20.1秒；使用真实Tokio计时，分页与原核验超时测试并行执行。新旧任务的取消窗口通过暂不poll旧Future确定性覆盖，不依赖线程竞态或sleep猜测。

| 新增场景 | 实际断言 |
| --- | --- |
| 同站重复分页／另一站独立 | 第二个Future不poll，原扫描仍Scanning、游标未变；另一站可完成；原请求与后续页可继续提交 |
| 新扫描替换旧分页／旧核验 | 旧Future未退出时新请求busy，新扫描不被暂停；旧响应丢弃后新页成功 |
| 分页暂停后单图核验 | 暂停不提前释放额度；旧分页退出后核验可恢复 |
| 调用者丢弃分页Future | 响应析构、额度释放，同一未提交页可重试 |
| 第二页超时与重新刷新 | 20秒后暂停、保留首批及旧镜像、不误标缺项；旧许可拒绝，新扫描可完成并正确标待核验 |

全量273项Rust离线通过：213项库测试、21项账号协调、9项认证模拟、30项查询；2项联网测试保持ignored。Rust格式／严格Clippy通过，Svelte检查0错误／0警告；普通Linux Release构建通过，没有启用`smoke-test`。前端逻辑未修改，未重跑前端行为组或GUI冒烟。

普通产物为`.tools/target/release/anime-wallpaper`，SHA256 `05d5e3766f4f147dcf904e033d377fecb5d70c21df2807a3342d07bee5e8c955`。本轮6份文档的251个本地文件链接均存在，TODO保留39个唯一任务ID，`git diff --check`通过。没有提交／推送、依赖安装或宿主配置变更。

## 限制与接续

没有真实账号成功／失效、收藏分页／个人评分／分级隐藏、单图权威HTTP或平台安全存储证据；没有账号写回，也没有实体交互、后台浏览竞争、整个进程树资源或跨平台验收。生产HTTP字节上限、共享调度与刷新事件仍需Provider接入时完成。相关TODO保持部分实现／未勾选。

下一主线继续在既有本地身份检查入口核验授权测试账号的真实成功与拒绝路径，仅保存脱敏结果；取得认证／集合契约后复用本次有界读取和既有镜像接生产只读流程。凭据只在本地输入，真实写回仍需要专门测试账号及可恢复操作授权。

## 整次扫描驱动追加批次

同日接续新增`CollectionPageRequest`与`AccountCollections::read_scan`。原有接口只驱动单页；新接口从已验证扫描的持久进度生成账号／页号／48条上限请求，逐页调用读取函数，单页原子提交成功后才生成下一请求。整个调用持有同一站点额度，避免多个扫描循环交错推进游标；单页／核验沿用同一额度，两站仍独立。读取函数延迟到超时／取消选择分支内执行，失效许可和额度超限不会创建Provider请求。

完成返回`Complete`，满1000页且仍有后续返回`Limited`；后者不推断缺项。网络或证据错误暂停当前扫描并保留已提交页，不自动重试或继续请求。暂停／切账号／退出／新扫描沿用取消及提交保护，旧调用收尾不影响新扫描。调用者丢弃整个Future会丢弃未完成响应并释放额度，原扫描的已提交游标保留；在同一有效会话下显式继续从未提交页读取，重启后仍必须重新认证并从第一页重扫。没有新增凭据、生产HTTP、数据库迁移或账号IPC／UI。

新增7项测试覆盖连续三页与跨页去重／空末页、已提交一页后的网络／错账号／错页／超48条失败保留、整次扫描与单页竞争及双站独立、暂停／退出后换账号／换扫描取消、失效／暂停／完成扫描及异站语义拒绝、1000页边界、丢弃后按已提交游标继续。1000页边界仅在测试专属临时库设置合法`next_page=1000`，不请求999个等价页面；不接触用户数据。7项定向测试通过；完整280项Rust离线通过（213库、28集合、9认证、30查询），2项联网测试仍ignored，fmt／严格Clippy和差异空白检查通过。

~~~bash
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --test account_collections scan_runner
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
git diff --check
~~~

本批只涉及Rust协调／私有扫描检查与文档，没有前端或构建配置变化，未重跑前端测试、类型检查或GUI，未生成普通Release；上文产物摘要属于前一批，不能代表本批源码。实际网络字节预算、生产刷新触发／进度事件、成功身份／真实集合与浏览竞争仍待接入验证。本批未请求源站、未读取凭据、未写源站收藏／评分、未提交／推送；M4相关整项保持未勾选。

## 认证拒绝与会话失效追加批次

同日接续修复账号读取的认证拒绝收尾。新增回归测试先复现：单页／整次扫描或单图核验收到规范化`credentials_rejected`后，协调层此前仍保留登录／镜像读取许可。现在复用退出逻辑撤销该站点内存会话和SQLite许可、取消读取、暂停未完成扫描；已提交镜像与已知个人状态保留，重新认证后仍可读取，新扫描从第一页重扫。仅可信Provider已经确认的认证拒绝使用该码；没有依据HTTP401／403、挑战页或登录页猜测源站契约，网络／受限／解析／身份不符／限流错误仍保留会话，不推断远端取消收藏。

拒绝收尾取得同一个会话锁后重新校验协调实例／账号代次、扫描许可或单图核验修订与扫描ID，校验至撤销之间不允许账号切换。旧请求的拒绝不会退出其他账号、同账号的新会话／新扫描，或覆盖已更新单图状态。新扫描使旧核验检查返回`collection_busy`时，该旧拒绝收尾转为`cancelled`；此转换仅用于拒绝收尾，不改变正常核验的繁忙含义。

新增4项集合集成测试与1项响应后收尾边界单元测试。集合测试覆盖分页／整次扫描拒绝、单图拒绝、临时错误保留、已可返回拒绝与取消同时就绪时保护新账号／新刷新；直接读取测试临时SQLite验证`account_read_sessions.remote_user_id`清空及扫描暂停，重登后验证原镜像／待核验状态保留与旧许可拒绝。边界测试直接替换响应已到达后的会话／扫描／核验修订，再运行拒绝收尾，确定性覆盖等待会话锁期间的竞态，不用sleep猜测调度。全部只用规范化模拟证据与测试临时目录，按RAII清理；不触碰用户数据。

实际检查：拒绝回归先有2项按预期失败；响应后边界补测首跑发现新扫描返回`collection_busy`，明确收尾语义并修复后复验通过。最终完整285项Rust离线通过（214库、32集合、9认证、30查询，2项联网测试仍ignored），fmt／全部目标及特性的严格Clippy、差异空白检查通过。命令为既有`npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml`、`fmt --check`及`clippy --all-targets --all-features -- -D warnings`，定向验证用`--test account_collections`及`rejection`过滤；完整回归未使用过滤。

本批没有前端、IPC、依赖、迁移或生产HTTP变化，未运行GUI／真实源站、未生成Release或更新试用快照；没有凭据读取、源站写回、提交／推送、依赖安装或宿主配置变更。错误码使用规则只是协调层契约，实际部署成功身份／会话失效、只读集合与Provider映射仍须本地授权账号验证，不能据模拟开放生产登录或勾选M4整项。

## 读取器调用中断恢复追加批次

同日接续修复生产只读入口`AccountReader`的调用中断恢复。回归先复现：中断单图核验任务并等待其退出后，协调层网络额度已经释放，但读取器仍永久返回`pending=true`，下一次核验被拒绝。此前协调层丢弃Future的测试不能覆盖这个外层状态。

读取器现在用弱引用记录当前调用的存活状态，强引用只由调用Future持有。状态查询、镜像分页、刷新或核验入口在同一状态锁内检查并恢复已中断调用；存活调用不触发恢复，没有后台清理任务与新会话竞争。中断登录撤销持久许可；中断刷新暂停未完成扫描并保留已提交页，重新刷新从第一页开始；已提交完成的扫描保留Complete。若协调层已因明确认证拒绝退出，则清除读取器旧身份。登录提交／撤销及刷新暂停的收尾完成前保留存活标记，覆盖收尾期间中断。数据库清理失败时返回存储错误并保留恢复标记，后续入口先重试清理，成功前不启动新的网络请求。

新增6项离线故障测试：

| 场景 | 实际断言 |
| --- | --- |
| 中断单图核验 | 响应释放，状态不再处理中，原会话／镜像保留，新核验成功 |
| 中断登录 | 旧会话材料释放、持久许可清空、无身份；重新认证恢复旧镜像 |
| 刷新已提交一页后中断 | 不先查询状态，直接读取镜像仍可恢复；24条保留、扫描Paused／下一页2；新刷新从第一页开始 |
| 完成提交后、读取器收尾前中断 | 不把Complete改为Paused，已提交镜像保留 |
| 明确拒绝后、读取器收尾前中断 | 清除旧身份，私有分页拒绝，重新认证恢复 |
| 恢复时数据库失败 | 保留恢复标记、不poll新Provider；修复临时库后同一请求代次可重试 |

测试使用oneshot与状态锁控制中断边界；完成／拒绝边界用有界超时内的协调状态轮询，不依赖sleep猜测调度。存储故障只在测试专属临时SQLite中重命名并恢复`account_scans`表，不操作用户库。定向读取器22项通过；完整离线Rust322项通过（251库、32集合、9认证、30查询，另2项联网ignored），fmt、全部目标及特性的严格Clippy与差异空白检查通过。复用项目现有隔离工具链及缓存，没有安装依赖。

~~~bash
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --lib providers::account_read
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
git diff --check
~~~

本批只改Rust读取器及其测试，没有UI／IPC／数据库结构／源站契约变化；未重跑前端或GUI，未重建Release，已有试用二进制不包含本次恢复修复。没有源站请求、凭据读取、源站写回、宿主修改、提交或推送。真实账号单图／失效、动态分页／隐藏／删除及完整集合仍待验，M4整项保持未勾选。
