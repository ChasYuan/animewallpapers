# 本地收藏批量取消与分页验证（2026-10-11）

任务：M3-01／M3-05部分。延续[本地收藏验证](local-favorites-2026-10-11.md)，新增当前页选择与批量取消，补齐管理UI分页实测；历史、收藏预览、导入导出及跨平台仍待完成。

## 行为

- 管理页支持逐项选择、选择当前页、清空选择。翻页、刷新、换站点或提交标签筛选清空选择和审阅状态；关闭后重新打开不保留选择。
- “批量取消所选”先显示站点、数量和具体图片ID，取消审阅不写入；只有确认后发送固定ID列表。当前页最多24条，不自动扩展到其他页、分级隐藏项、其他站点或后来新增的收藏。
- Rust入口严格校验单站点、1～48个不同正整数ID，先检查长度再建立去重集合。数据库短事务仅删除这些本地标记；不存在／已取消的ID不报错，回执返回实际取消数量。任一SQL失败整体回滚。
- 元数据、标签、账号镜像、下载记录和图片文件保留，不产生源站写入。成功后从当前条件第一页重新读取，清空选择并显示实际取消数量；失败显示错误，不乐观删行。
- 未新增迁移或依赖，继续使用现有专用存储线程及32项队列。

## 验证结果

环境：项目Node26.11.1／npm12.2.0／Rust1.99.0，Linux x86_64、KDE Wayland、系统WebKitGTK。未修改宿主环境。

- Rust122项通过：103单元、9账号模拟、10查询契约。新增4项验证明确ID／站点作用域／重复执行、非法与超限输入、首项删除后第二项SQL失败的整批回滚、隐藏项和新增项不被扩展取消；同时检查元数据、标签、账号镜像和下载记录仍在。
- 前端35项、性能脚本6项通过；类型检查零错误／警告，Rust fmt、全目标全特性Clippy `-D warnings`、Vite构建与冒烟JS语法检查通过。
- KDE Release `favorites-batch`通过：专用空库由测试构建生成30条yande.re模拟收藏（15 Safe／15 unknown）及1条Konachan模拟收藏，GUI验证：
  1. 第一页24条、第二页6条，前后页顺序一致、末页无下一页；翻页清空选择。
  2. 第二页选择6条、审阅站点／数量／ID；取消确认后权威数据库仍有30条。再确认取消6条，第一页24条和Konachan1条均保留。
  3. 标签 `first` 显示剩余4条，筛选清空旧选择；逐项选择2条并确认，回执2条，剩余总数22条。
  4. 主工具栏改Safe后管理页显示11条，确认取消当前页11条；All下剩余11条全部unknown，Konachan仍保留1条。
  5. 清缓存前后权威收藏结果一致。结束3张浏览卡片／3张解码，`passed:true`。
- 独立进程 `favorites-batch-restore`通过：恢复11条unknown和另一站1条，选择为0、无待确认操作；清缓存保留结果。结束3张浏览卡片／3张解码，`passed:true`。
- 普通 `npm run tauri -- build --no-bundle -- --locked --offline` 构建通过，最终 `.tools/target/release/anime-wallpaper` 不包含测试夹具IPC／注入脚本。

本轮GUI针对收藏管理和批量操作；千条网格的原型测试通过，未重复采集整个进程树性能或宣称预算冻结。历史网格WebView证据见上一轮记录。

## 复核

先按README运行检查；GUI构建使用：

```bash
npm run build
npm run rust -- build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
```

以新的项目专用目录设置 `XDG_CACHE_HOME`／`XDG_DATA_HOME`／`XDG_CONFIG_HOME`，按顺序运行 `ANIMEWALLPAPER_SMOKE=favorites-batch` 和 `favorites-batch-restore`，沿用[本地收藏记录](local-favorites-2026-10-11.md)的 `WEBKIT_DISABLE_DMABUF_RENDERER=1`、`timeout 45s` 启动方式。夹具入口仅在对应测试场景启用且要求两站收藏均为空；没有覆盖现有用户收藏。

实际数据保留在 `.tools/runtime/favorites-batch-2026-10-11/{cache,data,config}`，用于复核批量取消后的持久结果，不能直接作为初始空库重复运行种子场景。测试后重新构建普通Release；运行数据已忽略，不提交或清理其他目录。

## 边界

测试驱动真实WebView DOM／IPC／SQLite，列表和图片仍是既有脱敏样本／自绘SVG；两站收藏夹具是构造元数据，不代表Konachan在线接入通过。没有真实源站请求或写回，没有删除用户图片文件。

收藏预览、历史、版本化导入导出、AppImage、GNOME与Mac仍未验收，M3-01保持未勾选；没有提交、推送或发布。
