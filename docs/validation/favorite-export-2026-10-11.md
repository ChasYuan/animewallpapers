# 本地收藏版本化导出验证（2026-10-11）

任务：M1-02／M3-01／M3-05部分。本轮完成两站本地收藏JSON导出，格式见[格式v1](../LOCAL_FAVORITES_FORMAT.md)；导入合并、自选目录、完整业务备份、收藏预览和跨平台仍待完成。

## 实现

- 收藏管理页明确“导出两站全部本地收藏”，包含当前分级／标签隐藏项。原子读取同一SQLite只读快照，复用48条分页查询，5000条／16MiB硬上限，超限或损坏整体拒绝，不截断、不改变原库。
- 仅导出公开元数据字段，不导出本地标记ID、预览标识、账号镜像、个人评分、查询／查看历史、下载路径或图片文件。无账号凭据或源站写入。
- 专用存储线程生成JSON和写盘，不在UI／异步执行器执行；IPC只返回文件路径、条数、字节数与临时清理状态，不传整份JSON。界面独立导出忙碌／错误状态，关闭失效旧回执。
- 默认应用数据目录 `collection-exports`，独占临时文件、完整写入并sync、硬链接提交保证不覆盖已有目标，清理本次临时文件。Unix新目录0700、新文件0600，拒绝导出目录符号链接；不支持硬链接则失败。无新增迁移、依赖或宿主变更。

## 实际验证

环境：项目Node26.11.1／npm12.2.0／Rust1.99.0，Linux x86_64、KDE Wayland、系统WebKitGTK。

- Rust142项通过：123单元、9账号模拟、10查询契约。新增9项覆盖两站同ID、unknown／Explicit隐藏项、字段白名单与JSON转义、原库保护、空导出、101条完整分页与稳定顺序、5000成功／5001拒绝、520条大标签触发编码字节上限、损坏标签／缺失元数据拒绝、完整文件回执、重复新文件、目标碰撞不覆盖、已有 `.part` 保留、无效目录／超限写盘拒绝、符号链接拒绝。缺失元数据样本在测试内关闭外键构造损坏库，生产外键约束保留。
- 前端35项、性能脚本6项通过；Svelte零错误／警告，fmt、全目标全特性Clippy `-D warnings`、Vite构建、JS语法和差异检查通过。
- KDE Release `favorites-export`：测试专用空库生成30条yande.re模拟收藏（15Safe／15unknown）和1条Konachan。全局Safe下管理列表15条，但两次导出回执均31条，路径不同；完整权威收藏／设置结果导出前后相同，清缓存保留源数据。
- 独立进程 `favorites-export-restore`：恢复两站31条，再导出两份、清缓存，均保留旧文件与源数据。两次GUI复验结束3张卡片／3张已解码，`passed:true`且无错误提示。
- 直接读取最终4个JSON：均4674字节、格式版本1、31个不同站点图片键、15unknown／1Konachan；条目仅8个白名单字段，内容完全一致，文件权限0600，无 `.part` 残留。重启和缓存清理后4个文件仍在。
- 普通 `npm run tauri -- build --no-bundle -- --locked --offline` 构建通过；最终二进制无冒烟注入或夹具IPC。

首次GUI运行已经生成两份有效文件，但脚本在最后切回All后的图片解码完成前结束，整体 `passed:false`。补齐等待解码条件后，在新空目录完成上述两次复验；初次运行文件另行解析通过，没有当作首次GUI整体通过。

## 复核与边界

按README检查，构建 `custom-protocol,smoke-test` Release；在新的专用XDG目录顺序运行 `ANIMEWALLPAPER_SMOKE=favorites-export`、`favorites-export-restore`，使用 `WEBKIT_DISABLE_DMABUF_RENDERER=1` 和 `timeout 45s`。之后重建普通Release。

保留 `.tools/runtime/favorite-export-verified-2026-10-11/{cache,data,config}`（31条模拟收藏及4份导出）供复核；初次脚本等待失败的 `.tools/runtime/favorite-export-2026-10-11/{cache,data,config}`（同样31条和2份有效导出）亦保留。均已忽略，不覆盖用户目录，不提交运行数据。

GUI列表／图片仍为脱敏样本与自绘SVG，跨站收藏是构造元数据，不证明Konachan在线通过。没有真实源站请求／写回。未实测大导出同时浏览的进程树资源、真实空间耗尽／断电、跨平台硬链接及AppImage运行；性能脚本不等于这些验收。

导入合并、完整备份恢复、历史图片重新打开、收藏预览、双站在线、AppImage／GNOME／Mac仍待完成；M1-02／M3-01／M3-05保持未勾选。本轮未提交、推送或发布。
