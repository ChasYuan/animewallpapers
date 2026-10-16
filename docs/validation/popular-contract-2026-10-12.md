# 热门契约与有限列表接入（2026-10-12）

关联M0-03／M1-01／M2-06，另覆盖M2-08保存恢复。当前源码及普通Linux Release已接入yande.re最近24h、日／周／月热门和独立评分排行入口。热门单批最多40张，分级只过滤这批，不分页、不按隐藏项补足。Konachan、账号、高清／下载和其他平台能力未改变。

## 真实匿名HTTP

方法：`python3 scripts/probe_popular.py --output .tools/runtime/popular-2026-10-12`，初次19项GET，另用相同curl边界补测非法月份，脚本现含20项。固定HTTPS、无凭据／Cookie、无重定向；3个只读worker、连接8秒／总计20秒、正文2MiB。沙箱DNS不可用后通过工具审批执行。网页工具读取官方帮助／固定上游失败，本机HTTPS可读；两种证据不混用。

公开字段、IDs、时间戳、响应摘要及逐项结果保存于[JSON](popular-contract-2026-10-12.json)；全响应不入仓库。真实最小夹具为src-tauri/fixtures/yandere-popular-{recent,day,week,month}.json，只保留ID／尺寸／投稿者／总分／分级／标签／受控preview URL／created_at，不含账号状态、凭据、高清URL或图片正文。

| 请求 | 结果 | 采用边界 |
| --- | --- | --- |
| /post/popular_recent.json?period=1d | 200 JSON，40条，s／q／e，总分降序 | 近期入列，不等于近期上传或新增投票统计 |
| /post/popular_by_day.json?year=2026&month=10&day=10 | 200 JSON，38条，s／q，降序 | +09:00的10月10日上传图片 |
| /post/popular_by_week.json，日期同上 | 200 JSON，40条，s／q／e，降序 | 10月5日周一至11日周日；11日参数同集合 |
| /post/popular_by_month.json，日期同上 | 200 JSON，40条，s／q／e，降序 | 10月日历月；20日参数同集合，未来日期只选择其所在月份 |
| 四周期分别加tags=rating:safe／不存在标签／page=2&limit=3 | 所有12组IDs与相应原集合相同，仍含非Safe | 所测参数被忽略，不支持过滤或分页 |
| 日热门1970-01-01 | 200 JSON，[] | 正常空周期不是错误 |
| 日热门month=13 | 400，text/html | 真错误，不能当作空列表 |

日样本created_at范围为2026-10-09 15:24:37Z至10-10 14:45:22Z，全部38条落在+09:00日历半开区间 `[1791558000,1791644400)`；UTC日历不成立。网页明确显示“October 10, 2026”和周范围“October 05, 2026 - October 11, 2026”，页面时间戳偏移为+09:00。周／月样本分别落入同一站点时区窗口。应用固定采用已验证偏移并校验每项时间戳；部署未来改变时区会报契约错误，不能静默作为有效结果。

recent样本的created_at最早为2026-09-22，因此不以上传时间反推24h。固定Moebooru上游[控制器](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/controllers/post_controller.rb#L432)采用index_timestamp滚动窗口、当前score降序、limit40；[日期解析](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/controllers/application_controller.rb#L313)采用Time.local。上游解释与样本相容，但返回数据没有index_timestamp，不能独立验证24h精确起止或断言目标部署与该提交完全一致。

## 实现与保护

- 复用SearchSpec.Discovery；热门只允许yande.re、page1、limit40、默认排序方向及无其他筛选。日期先做闰年／范围校验，非法参数不发出请求。
- 独立热门API URL／解析器；auto只读该API，显式webpage请求前报错，不退回普通搜索。离线明确报不可用，不用三条离线夹具冒充热门。
- Rust先验证全部记录、40上限、总分顺序、日历时间与基础资源字段，再按全局分级过滤，unknown只在All显示；hasNext=false是有限批结束，不说明全周期图片总量。
- 同一有界HTTP、解析Semaphore、列表代次取消和受控预览令牌；UI用既有网格／查看／返回。热门期间标签及其他筛选不可用，点详情标签转普通搜索。
- 周期／日期／当前分级通过查询历史、命名搜索和首页保存／恢复；嵌套日期独立复制，保存条件不覆盖当前全局分级。启动仍离线，恢复热门时提示切实时读取。
- 评分排行使用已有order:score普通搜索契约，可翻页，和周期热门分开表达。

## 实际验证

环境：Linux7.2.9-2-cachyos／x86_64，Node26.11.1、npm12.2.0、Cargo1.99.0，复用项目node_modules和.tools专属Rust；未安装依赖或改变宿主配置。

| 命令／范围 | 结果 |
| --- | --- |
| npm run check | 0错误、0警告 |
| test:grid／search／discovery／completion／saved-search／pagination／preview／viewer | 8组共62项通过；新增日期／周界／恢复、有限批／迟到响应测试 |
| test:performance／test:validation | 12项脚本回归通过，不是实际性能测量 |
| npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml | 223项通过，1个真实网络测试默认忽略；新增四样本、分级与unknown、空／错误／缺字段／超量、隐藏坏记录、日期边界、路径拒绝与SQLite重启恢复 |
| npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml live_read_popular_through_rust_provider -- --ignored --nocapture | 单独获工具网络审批后通过，实际reqwest→有界body→阻塞解析读取四周期40／38／40／40张，Api、hasNext=false；不是Tauri IPC／可见UI验收 |
| Rust fmt --check／Clippy --all-targets --all-features -- -D warnings | 通过 |
| npm run tauri -- build --no-bundle -- --locked --offline | 普通Linux Release通过，非smoke-test、非安装包 |

普通Release位于`.tools/target/release/anime-wallpaper`，SHA256=`4eece167bd1c8ffa89ad2ed95e540322e760a3e0e55c5e2c5b7d1e2437e57c40`。用`bash scripts/run-trial.sh`运行最新构建；原search-preview压缩包没有更新，也没有改写原快照／用户runtime。

## 原生WebView与重启恢复补验

初次沙箱检查unknown／session_unavailable；通过工具审批只读检查实际桌面后为unlocked。随后构建smoke-test版本，运行`python3 scripts/measure_popular.py --output .tools/runtime/popular-ui-2026-10-12`。两次进程共用本次独立XDG目录，不读／写试用或日常数据，使用进程级Xwayland兼容变量；两阶段均正常退出并收尾本次进程组。

[回执JSON](popular-ui-2026-10-12.json)记录两个passed=true：

- popular-live：真实最近24h40张、固定2026-10-10日热门38张、切Safe、真实受控预览解码、查看返回仍保持日周期／日期、快速月→周切换、无下一页／标签禁用、保存命名查询并设首页。最终周Safe有限批1张，记录2次解码断言。
- popular-restore：另一个进程从同一独立SQLite启动，首页／最近查询均保留周热门与2026-10-10日期，当前分级Safe；启动默认离线，切live后真实读取并解码，最终1张／无下一页，1次解码断言。

每次原生窗口日志均为visible=true、minimized=false、focused=true；测试断言document.visibilityState=visible并取得实际requestAnimationFrame，页面预览naturalWidth>0。证据为实际Tauri IPC／DOM合成事件／显示状态／解码，**没有截图视觉审阅或实体键盘／触控板验证**；不能推广为全站、所有分级、热门全部正文解码或呈现性能通过。

测试副本SHA256=`c03b1db6fa45ff33a9103a0742e62c05442e3231e493c2389ddf9a5066834288`，日志、独立测试库和缓存保留于`.tools/runtime/popular-ui-2026-10-12`作诊断依据，不入Git、不当试用用户数据；测试后重新构建普通Release。没有新依赖／宿主配置／真实账号或源站写入。

剩余：更多分级／隐藏批及空周期的实际UI、显式网页错误后切API、点标签转搜索与锚点、实体输入、高DPI／窄窗、完整性能／长期资源，以及精确24h入列窗口／Konachan／网页热门等。M2-06保持部分实现／验证，不勾选整项。

收尾复核：266个当前文档本地链接有效、两份新增回执JSON可解析、git diff --check通过；普通Release重新构建后摘要如上，测试专用M0_SMOKE_START标记不在普通二进制中。未提交／推送或更改远端历史。

## 四周期／四分级窄窗与恢复追加复验（2026-10-16）

M2-06。普通界面补充真实证据边界：最近24h使用站点提供批次，响应缺入列时间，精确起止无法独立核验。没有新增源站端点／账号／写操作，也未把该窗口升级为已独立验算。

新增smoke矩阵以独立XDG、匿名真实API、当前生产过滤与虚拟列表，遍历每个有限批的全部图片身份但回执只记录数量；四周期×All／Questionable／Explicit／Safe共16组，≤40／无下一页、标签禁用、逐卡分级和完整虚拟窗口覆盖。矩阵阶段通过既有测量桥关闭图片，仅Safe日热门阶段恢复生产预览、查看／返回及首页保存，再新进程恢复。Rust／Python都核对唯一16组合、计数／覆盖、实际CSS宽度／DPR和无横向溢出；旧普通／非矩阵产物在窗口或联网前拒绝。

```bash
python3 scripts/measure_popular.py --matrix --output .tools/runtime/popular-matrix-2026-10-16-d
```

[两阶段机器回执](popular-matrix-ui-2026-10-16.json)通过并绑定固定二进制与7份源码／结束时不变。原生请求400×700在本机1.5缩放下实际宽266 CSS像素、DPR1.5；每个批次主滚动区与文档无横向溢出，网格进入可见区后遍历完整窗口，非仅后台DOM读取。下列数值只代表本批API数据，不固化为路由契约：

| 周期 | All | Questionable | Explicit | Safe |
| --- | --- | --- | --- | --- |
| 最近24h | 40 | 30 | 8 | 2 |
| 2026-10-10日 | 38 | 26 | 0 | 12 |
| 2026-10月 | 40 | 21 | 19 | 0 |
| 2026-10-05～11周 | 40 | 23 | 17 | 0 |

每组visited等于posts；空Explicit／Safe是有限批内过滤结果，不能说明周期没有图片，界面仍显示完整批／不补足／无分页说明。旧报告周Safe1张不再作今天的保证。使用本批非空的日Safe12张完成两次解码断言和查看返回；首页按日／固定日期／Safe保存，实际下次进程默认离线恢复后再切Live，12张及预览解码通过，未把设置成功当重启证据。

a仅测试窗口缩放白名单缺新场景，在联网前停止；b／c已走完四周期元数据但回执宽度误设CSS≥320，且最终查看沿用已变为空的周Safe样本，未计为通过。保留各失败产物／源码；增加有界阶段／观察日志后确认真实CSS266，修订坐标校验为240～410＋DPR／完整覆盖，查看改用本批有正样本的日Safe。d两阶段通过，不覆盖或粉饰原失败，不以重复请求推断精确站点窗口。

前端类型0错误警告／11组111项、分级日期3项、热门Provider6项／1 ignored、矩阵Rust风险1项与Python5组、全工具67项及fmt／严格Clippy通过，最后坐标／DPR修订风险另定向复验。普通Release恢复见开发日志。没有真实账号、源站写入、非Safe图片正文、实体输入／触控板、最终显示器像素、其他平台或精确index_timestamp验证；不勾选整个M2-06。
