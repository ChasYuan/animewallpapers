# 本地收藏导入合并验证（2026-10-11）

任务：M1-02／M3-01部分。接入版本1收藏JSON选择、审阅、确认合并；格式与策略见[格式说明](../LOCAL_FAVORITES_FORMAT.md)。无新依赖、迁移或宿主变更。

## 实现与边界

- 选择文件前端检查16MiB并严格解码UTF-8，IPC只传JSON，Rust再次限制大小、完整严格解析。版本1、最多5000条，拒绝未知／重复字段、重复键／标签和无效元数据；合并后最多5000条。不导入图片正文、路径、资源令牌或私有账号状态。
- 审阅展示文件总数、已有数、新增数，不写库；确认重新核对SHA-256字节摘要和合并数量，变化则拒绝并要求重新审阅。摘要不提供签名或来源保证。
- 单事务只增加缺失标记；已有记录和标签保留，包括未收藏的旧元数据。新增元数据只在图片不存在时写入。逆序插入保留文件内同站点顺序；重复合并不提升旧标记。错误整批回滚，损坏旧记录不覆盖。
- UI独立导入状态／代次，选择新文件清除旧审阅；关闭失效旧回执，已确认提交的操作继续。全局分级继续过滤管理列表，unknown保持unknown。无网络或源站写回。

## 实际验证

环境：项目Node26.11.1／npm12.2.0／Rust1.99.0，Linux x86_64、KDE Wayland、系统WebKitGTK。

- Rust149项通过（130单元、9账号模拟、10查询契约）。新增7项覆盖两站同ID、已有收藏和取消后元数据保留／顺序、审阅无写入、unknown分级、重复合并、设置与查看历史保留、无效版本／字段／枚举／ID／尺寸／标签／重复项整批拒绝、不回显秘密、空文件、字节与容量边界、摘要和成员变化拒绝、插入第二项时触发错误后图片／标签／标记整体回滚、损坏旧元数据保留、导出文件回环与磁盘数据库重启恢复。
- 前端35项、性能脚本6项通过；Svelte零错误／警告，fmt、全目标全特性Clippy `-D warnings`、Vite、冒烟JS语法及差异检查通过。
- KDE Release `favorites-import`：独立空库，WebView通过 `File`／`DataTransfer` 将构造JSON送入实际文件控件的change事件，执行真实文件字节读取、IPC及SQLite。无效文件提示错误；3条跨站文件审阅不写库，取消保留空库；确认新增3条；重复合并新增0且权威记录／设置相同。审阅后取消其中1项，再确认被拒；重新审阅新增1并成功恢复。
- 独立Release进程 `favorites-import-restore`：恢复yande.re两条、Konachan一条（跨站同ID）；yande.re Safe仅显示一条，unknown保持隐藏。两次GUI均 `passed:true`、3卡片／3解码、无错误提示结束。
- 普通 `npm run tauri -- build --no-bundle -- --locked --offline` 构建通过，最终二进制不含冒烟注入或测试夹具命令。

## 复核与限制

构建 `custom-protocol,smoke-test` Release，在专用XDG目录顺序运行 `ANIMEWALLPAPER_SMOKE=favorites-import`、`favorites-import-restore`，使用 `WEBKIT_DISABLE_DMABUF_RENDERER=1` 与 `timeout 45s`；之后重建普通Release。保留 `.tools/runtime/favorite-import-2026-10-11/{cache,data,config}`，含3条构造收藏供复核，已忽略，不覆盖用户数据。

文件选择以WebView合成File验证读取流程，未操作系统文件选择门户，不能宣称原生门户或真实输入设备通过。GUI仍为脱敏列表与自绘SVG，导入元数据为构造样本，不证明Konachan在线或收藏预览可用。5000条与16MiB边界在Rust测试验证，未测大文件同时浏览的进程树资源、磁盘满／断电恢复。

自选导出目录、完整业务备份恢复、收藏预览、历史图片重新打开、双站在线及AppImage／GNOME／Mac仍待完成，相关完整任务保持未勾选。本轮未提交、推送或发布。
