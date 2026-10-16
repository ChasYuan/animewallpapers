# 收藏／历史按ID网页重开（2026-10-12）

任务：M2-03／M2-10及M3-01部分。收藏和图片查看历史重开沿用主界面的连接偏好：API、网页读取、自动API优先；离线仍只读取已有样本。查看页显示实际路径，自动回退另显示提示。当前仍为低分辨率预览，不是 `/post/show` 完整详情。

## 部署契约与证据

五条匿名HTTPS GET均200，禁重定向、2MiB正文上限，无凭据或源站写入。见[脱敏证据](lookup-webpage-source-2026-10-12.json)。

| 路径／条件 | 本轮结果 |
| --- | --- |
| `/post?limit=1&tags=id:1270237 rating:safe` | 正常列表DOM及单条独立 `Post.register(JSON)`，精确ID、Safe |
| 同ID，All（不加rating条件） | 同一ID、Safe |
| 同ID，Explicit | 已验证的正常空结果结构，没有图片注册数据 |
| 不存在ID 9007199254740991，All | 正常空结果，没有注册数据 |
| `/post.json` 同ID、Safe | 单项数组，ID与分级相同 |

新[最小网页样本](../../src-tauri/fixtures/yandere-lookup.html)仅保留必要DOM及公开元数据白名单；不保存完整网页、Cookie或令牌。复用既有正常空网页样本。上游[列表控制器](https://raw.githubusercontent.com/moebooru/moebooru/master/app/controllers/post_controller.rb)只作线索，开放能力依据目标站实测与Rust／WebView验证。官方帮助Web工具仍404，未据此声称新增官方详情契约。

## 行为和资源边界

- URL由Rust固定站点、ID和当前持久化分级生成，不接受存档URL或用户输入元标签。只解析DOM及JSON，不执行源站脚本；共享HTTP客户端和有界阻塞解析额度。
- 网页必须至多一个列表项，DOM和元数据完整、图片ID精确匹配、预览URL可信；当前分级在本地再次验证。unknown仅All可见。额外项、下一页、错误身份、布局变化／缺元数据／挑战／登录页均报错。
- 正常空结果表示当前不可用，不能区分已删除、权限隐藏或分级不匹配，不删除原收藏／历史，不自动回退。
- Auto只在既有 `access_restricted`／`endpoint_unavailable`／`unexpected_response`／`contract` 类API错误后读一次网页；断网、限流、身份错误、取消和不可用不回退。显式API不回退，显式网页不调用API。两路失败保留API错误码和网页错误。
- 保留单个重开请求槽、独立lookup代次、主列表代次和分级复核；取消时撤销重开资源，原列表不被替换。已经开始的阻塞解析仍持有额度直到完成。IPC响应为 `{ post, connection, fallbackReason }`，只传DTO和受控资源标识。
- 无新增依赖、数据库迁移、账号行为或宿主配置变更。

## 实际验证

环境：既有Node26.11.1／npm12.2.0、项目Rust1.99.0、Linux x86_64／KDE Wayland／系统WebKitGTK；进程级 `WEBKIT_DISABLE_DMABUF_RENDERER=1`。

- Rust183项通过（144单元、9账号模拟、30查询契约）。新增4项覆盖网页身份／分级／unknown／可信URL、正常空结果与错误页／非JSON脚本／超界、路径选择及一次回退／两路失败、不回退错误与离线偏好。既有lookup取消、旧资源失效和单槽测试通过。
- 前端57项、性能脚本6项通过；Svelte零错误／警告、Vite构建、Rust fmt、全目标全特性严格Clippy及冒烟JS语法检查通过。
- KDE `saved-reopen-webpage` 通过：真实Rust IPC逐次网页／API／Auto按ID读取并CDN解码，实际路径与回退标志正确；缺图报不可用且收藏快照不变。主UI切Safe实时网页后，收藏／历史两入口都显示网页路径并解码，关闭重读与原按钮焦点通过。切Explicit后同图不可用，最后恢复Safe离线三图。报告 `passed=true, posts=3, decoded=3, stage=complete, alert=""`；最终offline是恢复状态，实时检查在此前完成。
- KDE既有 `saved-reopen` 和独立进程 `saved-reopen-restore` 两项均通过：取消、收藏／历史查看及返回焦点、缺图重试、Konachan明确拒绝、原记录与网格保护、重启恢复；两份报告均 `passed=true, posts=3, decoded=3`，无alert。
- 最终 `npm run tauri -- build --no-bundle -- --locked --offline` 通过，生成不启用smoke-test的普通Linux原生Release `.tools/target/release/anime-wallpaper`。不是AppImage，未提交／推送或运行远端CI。相关Markdown本地链接、证据JSON及 `git diff --check` 均通过。

运行与日志保留在 `.tools/runtime/lookup-webpage-2026-10-12/` 和 `.tools/runtime/lookup-regression-2026-10-12/`；仅本项目隔离XDG数据，没有改动日常用户应用数据。清理时先确认目录仍归本次测试，再处理对应目录，不删共享缓存或其他运行数据。

重放新KDE场景：先 `npm run tauri -- build --no-bundle --features smoke-test -- --locked --offline`，使用独立XDG目录和 `ANIMEWALLPAPER_SMOKE=saved-reopen-webpage` 启动原生可执行文件。此流程需要桌面及网络；离线解析／路由测试由常规Rust测试覆盖。

## 未完成项

真实API受限后自动回退仅模拟验证，未人为制造源站故障。新网页契约只实测此Safe图片及上述All／隐藏／缺图场景；更广泛图片、Questionable／Explicit成功读取、完整详情／文件变体／画师标签、Konachan、GNOME／Mac、AppImage及性能预算仍待验。M2-03／M2-10／M3-01保持未勾选。
