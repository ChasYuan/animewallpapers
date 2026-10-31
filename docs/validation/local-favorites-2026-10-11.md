# 本地收藏基础闭环验证（2026-10-11）

任务：M1-02／M3-01／M3-05部分。交付查看页收藏开关及独立元数据管理；收藏图片预览、批量清理、历史、导入导出和跨平台仍未完成。

## 数据和操作边界

- Rust保存当前列表中的可信图片快照，添加IPC只接收受控图片标识，不接收前端提交的元数据、URL或文件路径。注册快照随列表代次清除，过期／未知标识拒绝；正常列表受48条限额约束，千条仅限测试构建。
- SQLite 007新增 `post_tags` 表及 `(site,tag,post_id)` 索引；旧收藏和设置保留，旧记录无标签时返回空标签，不虚构源站数据。按站点＋图片唯一，重复添加刷新元数据但保留原收藏ID／顺序；元数据、标签和收藏标记在同一事务提交，失败全部回滚。
- 取消只删本地标记，不删元数据、账号镜像、下载或文件。SQLite仍由原专用线程和32项队列管理；状态与列表读取不阻塞UI执行器。
- 查询按站点和全局分级执行；unknown仅在All可见。单个标签精确匹配，按字面值／大小写查询，不使用LIKE、别名或源站查询规则。接口每页1～48条，管理UI每页24条；多取1条判断下一页，keyset游标不依赖offset，UI最多1000页并只保留当前24条记录。
- 查看页读取状态成功后才允许添加／取消，写入回执后更新，失败独立提示。切图／卸载使旧状态回执失效；管理列表读取失败不显示伪空结果。当前管理页只有元数据，无收藏预览／重新抓取，移除后回到第一页重新读取。
- 本地收藏与源站收藏独立，不产生远端写入。清缓存只操作预览目录；元数据中不持久化资源租约或图片标识，不包含认证凭据。

## 实际验证

环境：项目 Node26.11.1／npm12.2.0／Rust1.99.0，Linux x86_64、KDE Wayland／系统WebKitGTK。未安装依赖、未改变宿主配置。

- Rust离线118项：99单元、9账号模拟、10查询契约；新增9项覆盖重复添加／站点隔离、取消保留业务数据、unknown分级／标签字面匹配、插入删除间的keyset分页／索引、事务回滚、损坏标签保留报错、输入限额、006→007迁移、存储线程重开，以及可信标识代次清理。
- 前端35项和性能脚本6项通过；`npm run check`零错误／警告，Rust fmt、全目标／全特性 Clippy `-D warnings`、Vite构建和冒烟JS语法检查通过。
- `favorites-save` KDE Release WebView通过：真实查看按钮打开、添加→取消→重加、切到第二图添加、独立列表显示2条、`tattoo`筛选1条、非法多标签报错且数据保留、换站隔离、取消第二图、清缓存保护、任意标识拒绝。结束3张卡片／3张解码，`passed:true`。
- 独立进程 `favorites-restore` 通过：恢复第一图及尺寸／标签，详情恢复收藏状态。仅测试构建在第二图状态IPC中延迟500ms，切回第一图后等待700ms，旧回执没有覆盖当前状态；返回第二图确认其未收藏，第一图取消后管理列表为空。结束3张卡片／3张解码，`passed:true`。
- 独立 `grid` 千条回归通过，结束6张挂载／解码，既有可见优先、卸载／资源释放及滚动／缩放断言通过。
- 最后普通 `npm run tauri -- build --no-bundle -- --locked --offline` 成功，产物 `.tools/target/release/anime-wallpaper` 不包含测试注入或500ms延迟。

测试期间修正了两处测试方法：首次点击卡片容器没有打开查看页，改为实际预览按钮；前端替换IPC函数未使回执延迟生效，改为明确的Rust测试特性延迟。修正后对应场景通过，没有把超时场景记为成功。

## 复核方法

基础检查使用README中的命令。GUI先构建测试版：

```bash
npm run build
npm run rust -- build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
```

使用新的项目专用运行目录，从空库开始依次运行以下两个独立进程。现有复核数据在 `.tools/runtime/local-favorites-2026-10-11/{cache,data,config}`，最终取消后无收藏标记；不要将其当作新空库的保存场景重复使用。

```bash
env XDG_CACHE_HOME="$PWD/.tools/runtime/local-favorites-2026-10-11/cache" XDG_DATA_HOME="$PWD/.tools/runtime/local-favorites-2026-10-11/data" XDG_CONFIG_HOME="$PWD/.tools/runtime/local-favorites-2026-10-11/config" WEBKIT_DISABLE_DMABUF_RENDERER=1 ANIMEWALLPAPER_SMOKE=favorites-save timeout 45s .tools/target/release/anime-wallpaper
env XDG_CACHE_HOME="$PWD/.tools/runtime/local-favorites-2026-10-11/cache" XDG_DATA_HOME="$PWD/.tools/runtime/local-favorites-2026-10-11/data" XDG_CONFIG_HOME="$PWD/.tools/runtime/local-favorites-2026-10-11/config" WEBKIT_DISABLE_DMABUF_RENDERER=1 ANIMEWALLPAPER_SMOKE=favorites-restore timeout 45s .tools/target/release/anime-wallpaper
```

网格使用 `.tools/runtime/favorites-grid-2026-10-11/{cache,data,config}` 和 `ANIMEWALLPAPER_SMOKE=grid`。测试后重新构建普通Release。运行数据均已忽略，保留用于后续核验；无需清理宿主或共享缓存。

## 未验证项

管理UI的多页真实数据交互尚未单独冒烟；55条收藏的分页、插入／删除边界由离线数据库测试验证。Konachan的收藏存储隔离使用构造元数据，不等于该站真实浏览成功。全部GUI使用既有yande.re脱敏列表和离线自绘SVG，没有真实源站请求、账号、图片下载或远端写入。

AppImage、GNOME、Mac、真实输入设备、收藏图片预览、批量清理、历史与导入导出仍待验收。M3-01保持未勾选，没有提交／推送／发布；本轮证据不提升整个应用的完成状态。

## 本页按需缩略图（2026-10-17）

复用单ID读取契约、全局分级与Preview管线；用户明确加载本页，每页最多24项、元数据并发2、单会话每个键只尝试一次，不导入或持久化缩略图URL。开始请求在首个await前预留顺序，旧数据库快照晚到不能替换新页；会话绑定收藏页键与代次，读取前后核对收藏和分级，只有当前可信源站预览可以登记。缩略图token不登记为业务Post，因此不能借此写历史、保存高清或修改收藏。返回本地页、隐藏、关闭或新查询时取消；失败和缺图只显示对应错误。

新XDG的最终d批次两阶段通过：File原文导入26条yande.re＋1条Konachan；第一页1张离线样本实际解码、23项缺图错误；重载绑定新资源地址，越页ID拒绝；实际400逻辑宽窄窗无横向溢出；24＋2分页、隐藏、快速关闭、下一进程重开，已登记缩略图资源均回到基线。库与外键完整，27份原元数据、跨站同ID和缺图收藏保留，查看历史／账号／队列／下载无新增。另在全新XDG下经界面切Safe与live，实际按ID读取#1270237并完成CDN预览WebView解码；本地导入的100×200／分数5等元数据不被源站覆盖。见[结构化证据](favorite-previews-2026-10-17.json)。

首个产物识别条件依赖被优化的Rust字符串，启动前拒绝，已改为编入JS的固定标记；a／b在重载检查中读取旧DOM，未等待新地址，失败保留。修正为等待新租约地址解码后，最终d全流程通过；测试脚本、二进制和相关源码冻结于专属runtime。该证据不替代实体输入、长期资源／竞争预算、Konachan或跨平台，也不勾选M3-01整项。
