# 收藏／查看历史图片重开验证（2026-10-11）

任务：M2-03／M3-01部分。收藏和查看历史管理页增加单图查看，重新读取元数据及受控preview；不实现sample／原图、完整详情或收藏缩略图网格。无新依赖、迁移或宿主变更。

## 实现

- 实时模式仅开放已实测的yande.re API按ID读取，`/post.json?limit=1&tags=id:<ID> [rating:<当前分级>]`；不继承主列表网页偏好，也不自动HTML回退。界面明确此限制。Konachan按ID读取未验证，返回明确错误。离线模式仅重放现有契约样本，缺图提示切换实时，不能生成伪图片。
- IPC只接受站点／正整数ID和数据模式，不接受本地存档的URL或任意元数据。分级读取Rust当前持久设置，返回前再次核对。按ID实时结果最多1条，身份必须完全匹配；空数组只表示当前分级／权限下不可用或缺失，不删除收藏／历史。unknown仅All可见。UI不能精确表示的大ID拒绝读取，原记录保留。
- 复用HTTP客户端、状态／Content-Type检查、2MiB元数据上限、后台解析及既有CDN白名单。仅解析取得的预览地址进入资源表，存档不是可信源站结果。读取失败提供重试／取消，不自动重试或写回。
- 独立单请求额度、取消代次与额外单图片槽，不替换主列表／查询历史。关闭、换管理筛选、查询代次变化或分级变化使旧请求失效；取消移除自己的元数据、令牌和预览租约，原网格资源保留。HTTP结果未知也不会改变源站状态。
- 复用现有查看页适应／缩放／平移、本地收藏按钮与成功解码后记录历史。关闭返回管理页原按钮。管理页元数据仍是本地快照，查看后的历史顺序／收藏变化可通过刷新重读；没有把单图重开宣称为完整管理网格。

## 当前验证

环境：项目Node26.11.1／npm12.2.0／Rust1.99.0，Linux x86_64、KDE Wayland、系统WebKitGTK。

- Rust154项通过（135单元、9账号模拟、10查询契约），新增5项：固定URL／ID／站点范围，真实最小样本与严格身份／条数、空结果／分级／unknown／挑战内容／恶意CDN，离线仅样本，单槽与取消保留原列表租约、过期注册拒绝、单请求额度释放。
- 前端38项、性能脚本6项通过；Svelte零错误／警告，fmt、全目标全特性Clippy `-D warnings`、Vite构建、冒烟JS语法及差异检查通过。
- KDE Release `saved-reopen`：独立空库，实际查看已解码样本并保存本地收藏／历史，导入两个构造缺图／Konachan记录。收藏请求取消、再次成功重开、返回焦点／原网格令牌保留、重开租约释放、缺图与重试不删除／覆盖收藏、Konachan未验证提示、查看历史重开和返回焦点均通过。结束 `passed:true`，3卡片／3解码，无错误提示。
- `saved-reopen-restore`首次取消用例因没有200ms测试延迟，样本已成功打开查看页，等待取消控件超时（`passed:false`，3卡片／4解码，阶段saved-reopen-cancel）。为重启场景加入与首轮相同的测试专用延迟后复验通过（`passed:true`，3卡片／3解码）；复用首轮数据库，收藏／历史重开及错误后的原收藏保护通过。生产没有该延迟。
- KDE Release `saved-reopen-live`：通过实际Rust命令匿名读取1270237，取得精确身份、申请受控预览租约、实际CDN读取、WebView decode成功，释放／取消后原网格令牌保留。结束 `passed:true`、3卡片／3解码。此场景验证服务／CDN链路，界面按钮交互另由离线场景验证，不冒充实时UI全流程。
- 普通Release `npm run tauri -- build --no-bundle -- --locked --offline`通过，15.94秒完成Rust构建，已移除smoke-test功能／测试注入；产物为`.tools/target/release/anime-wallpaper`，不是AppImage。最终fmt及全target／全feature严格Clippy通过。

## 真实源站契约

2026-10-11，正常匿名HTTPS GET、固定客户端UA、不跟随重定向，无凭据或源站写操作：

| 请求 | 实际结果 |
| --- | --- |
| yande.re `/help/api` | 200，正常HTML；tags参数支持网站的meta-tags |
| `/post.json?limit=1&tags=id%3A1270237` | 首次TLS EOF失败；补测200 JSON数组1条，id1270237、rating=s、4000×2250 |
| 同ID追加`rating:safe` | 200 JSON数组1条，精确ID一致 |
| 同ID追加`rating:explicit` | 200 JSON空数组 |
| ID9223372036854775807 | 200 JSON空数组 |

正常完整响应1921字节，仅保存8个公开字段的426字节最小样本 [yandere-by-id.json](../../src-tauri/fixtures/yandere-by-id.json)，无凭据、登录Cookie、个人评分、下载路径或整图。官方文档是参数线索，实际响应与Rust／CDN运行验证是当前部署依据；上游[按ID查询讨论](https://github.com/moebooru/moebooru/issues/144)仅辅助理解，不能替代部署实测。[官方API文档](https://yande.re/help/api)在网页工具失败、直接HTTPS读取成功，不掩盖这一区别。

## 复核与限制

构建`custom-protocol,smoke-test` Release，专用XDG目录顺序运行`saved-reopen`／`saved-reopen-restore`；另用新目录运行`saved-reopen-live`。使用`WEBKIT_DISABLE_DMABUF_RENDERER=1`与`timeout 45s`，最后重建普通Release。保留`.tools/runtime/saved-reopen-2026-10-11/{cache,data,config}`（两站3条构造／样本收藏和查看历史）及`.tools/runtime/saved-reopen-live-2026-10-11/{cache,data,config}`供复核；已忽略，不覆盖用户数据。

WebView操作为合成事件和程序化焦点，不代替实体输入、屏幕阅读器／高DPI与跨平台。未实测已删除／私密图片、真实挑战页、TLS故障恢复矩阵或大量重开时的整个进程树资源。没有真实源站收藏／评分写回；只有明确点击现有本地收藏按钮才修改本地标记。Konachan、按ID HTML回退、完整详情／变体、下载／壁纸、AppImage／GNOME／Mac仍待完成，完整任务保持未勾选。本轮未提交、推送或发布。
