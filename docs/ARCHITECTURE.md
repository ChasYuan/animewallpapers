# 当前架构与后续边界

更新：2026-12-27。当前应用采用 **Electron 主界面／受限会话传输＋原 Svelte 5 界面＋Rust 业务核心／SQLite（schema 23）**。Yande.re 全部业务走 Rust API；Konachan 走同 Session 隔离世界受限流式 API（含 20 MiB 专用 JPEG），仅保留人工验证窗口与固定本站退出清理；旧 Tauri 外壳、WebKit／GTK／DOM 解析、HTTP Range 续传原型、零调用远程收藏镜像扫描命令、`AccountVote`/`SyncHistory` 与 `account-write` 特性以及生产 worker 内的诊断探针命令与专属 smoke 入口均已退役。当前程序身份与验证边界见[STATUS](../STATUS.md)，待办见[TODO](../TODO.md)。

## 技术与模块

产品元数据统一维护在 `desktop/app.json`，与 `package.json`、`backend/Cargo.toml` 版本保持一致。Rust 使用进程级 Tokio 运行时；远端验证窗口不挂载本地桥接；主界面仅通过有界 JSON IPC 与受控 `preview://` 二进制流与主进程／worker 通信。

| 层 | 权威入口与职责 | 修改与复用原则 |
| --- | --- | --- |
| UI | [App.svelte](../src/App.svelte)、[src/lib](../src/lib)：标题栏、搜索与发现、虚拟网格、详情查看器、本地图库、账号、下载与快照面板 | 复用现有组件、`text.ts` 文案、分页／回执／代次／组合输入工具；UI 不作为业务权威状态 |
| Desktop Host | [desktop/main.cjs](../desktop/main.cjs) 及 `desktop/*.cjs`（含 `desktop/platform.cjs`、`desktop/browser-role.cjs`）：跨平台路径/标题栏/权限适配、窗口状态、清单校验、私有管道、按站隔离 Session、受限 API／JPEG 流与恢复副本启动 | 启用 `sandbox`＋`contextIsolation`、禁用远端 Node；OS 差异集中在 `desktop/platform.cjs`，核验 IPC 发送者与 frame，固定 HTTPS 路由与正文上限 |
| Commands | [desktop.rs](../backend/src/desktop.rs)、[lib.rs](../backend/src/lib.rs)：命令分派、作用域与代次校验、预览／详情生命周期 | 仅扩展所需命令，事务／HTTP／状态机留在业务层 |
| Core | [core.rs](../backend/src/core.rs)、[core/](../backend/src/core)、[sites.rs](../backend/src/sites.rs)：模型、`SearchSpec`、分级、变体查看预算、站点能力与错误分类 | 通用校验归 Core，站点契约能力归 `sites.rs`，原始字段解析归 Provider |
| Providers | [providers/](../backend/src/providers)：Yande.re Rust API、Konachan Session API、标签补全／类型、排行、投稿者与账号读取／写回适配 | 站点差异留在适配层；缺失字段不当空集合或 0 分，不从 HTML 补数据 |
| Resources | [resources.rs](../backend/src/resources.rs)、[resources/](../backend/src/resources)：图片登记、token／租约、代次、导航快照、内存＋磁盘缓存与调度取消 | 缩略图、查看器高清与保存共用资源许可，不另建下载器或绕过校验 |
| Storage | [storage.rs](../backend/src/storage.rs)、[storage/](../backend/src/storage)、[migrations/](../backend/migrations)：专用线程、短事务、schema 23 迁移、收藏／历史／镜像／同步队列／下载／快照 | 新增持久化变化须追加版本化迁移，保留旧枚举可读性 |
| Auth／Sync | [auth.rs](../backend/src/auth.rs)、[accounts.rs](../backend/src/accounts.rs)、[accounts/sync.rs](../backend/src/accounts/sync.rs)、[login_persistence.rs](../backend/src/login_persistence.rs)：双站会话隔离、钱包持久化、持久写队列与权威回读 | 同图写串行、写前持久化、写后权威读回；超时按未知处理，先核验再决定操作 |
| Downloads | [downloads.rs](../backend/src/downloads.rs)、[downloads/](../backend/src/downloads)：有界传输、完整解码校验、目录许可、不覆盖写盘、重启核验与记录淘汰 | 复用图片与目录许可，不从历史 URL 或任意路径重放 |
| Platform | [platform.rs](../backend/src/platform.rs)、[platform/](../backend/src/platform)、[instance.rs](../backend/src/instance.rs)：跨平台文件／目录原语（Linux `linkat`/`O_NOFOLLOW` 与 Windows `MoveFileExW` 不覆盖、Reparse Point 拒绝、Windows 非法文件名安全清洗）、Linux Secret Service／Windows Credential Manager 凭据、`xdg-open`/`ShellExecuteW`、单实例锁与父进程看门狗 | 下载、缓存、导出、备份与恢复选择共用平台层，不在业务模块复制分叉实现 |

### 按用户动作接通已有链路

| 用户动作 | 主要链路 | 修改边界 |
| --- | --- | --- |
| 搜索／看图 | UI → Commands → Core／Providers → Resources → `preview://` 流 | 查询语义在 Core／Provider；图片正文走有界二进制流，不进业务 JSON |
| 本地收藏／我的标签 | UI → Commands → Storage → 回执／读回 | 事务内提交修订；回执不明先只读核对，不自动重发 |
| 单图评分写回 | ViewerAccountScore → Commands → AccountReader／Sync → Provider／Storage | 复用详情权威观测（每站 1 条／5 分钟／按账号代次隔离）与单次许可；写后权威读回，未知不缓存不自动重发 |
| 下载／重试 | UI → Commands → Downloads → Resources／Provider＋Storage → 不覆盖提交 | 复用目录与图片许可；确认原文件缺失并重获能力后才允许显式重试 |

## 统一Electron架构与剩余目标

```text
Svelte UI → 有界桌面 IPC → Electron 主进程 → Rust worker 业务核心
                                            ├─ Yande.re API 适配 → Rust HTTP
                                            └─ Konachan API 适配 → 私有有界管道
                                                                    ↓
                                                   Electron 同 Session 隔离世界 fetch → API / JPEG
                                                             ↑ 同一受控加密持久／内存 Session
                                                   隔离的官网验证窗口
Rust Resources / Downloads / Storage → 许可、缓存、不覆盖写盘、镜像与持久队列
```

- **传输与安全**：Konachan 列表（`post.json` v2 含标签类型）、补全、投稿者、认证、评分与受限 `/jpeg/` 走 `desktop/frame-api.cjs`＋`desktop/frame-jpeg.cjs` 在隔离世界执行的固定 HTTPS 流式 fetch（拒绝重定向、逐块限字节、超时与取消背压）；不读 DOM、不导出 Cookie、不提供任意 URL／脚本代理。首次访问在隐藏窗口静默预热 `post.json`，Cookie 有效时全程不弹窗；仅在 `onHeadersReceived` 确认挑战／非 JSON 时显示该窗口等待人工验证，新文档加载完成时最多 4 次固定只读核验通过后自动隐藏、刷盘并刷新。
- **有界实现（源码权威入口）**：网络／租约／缓存见 [resources.rs](../backend/src/resources.rs)、[scheduler.rs](../backend/src/resources/scheduler.rs)、[disk.rs](../backend/src/resources/disk.rs)；前端预览队列见 [preview-queue.ts](../src/lib/preview-queue.ts)；SQLite 容量（队列 32、镜像每账号 24000、下载 1000／同步 1000 每账号）见 [storage.rs](../backend/src/storage.rs) 与 [mirror.rs](../backend/src/storage/mirror.rs)；高清与下载见 [viewer.rs](../backend/src/resources/viewer.rs) 与 [downloads/manager.rs](../backend/src/downloads/manager.rs)。

### 当前迁移实现与兼容退出条件

- 构建（`scripts/build_desktop.py`）与启动（`desktop/layout.cjs`）共同校验前端、宿主、源码输入与实际 worker 版本／SHA-256／字节数；预检通过后发布 `.tools/desktop-build-<profile>.json`。
- 兼容退出已完成：默认与全特性 Cargo 依赖均不含 Tauri／WebKit／GTK／`dom_query`，前端不含 Tauri API／CLI；`ConnectionPreference::Webpage` 等旧持久枚举仅保留反序列化兼容，不再开启网页业务；`desktop/webpages.cjs` 的 `read` 仅接受带账号代次的固定本站退出清理。
- 详情普通星级评分是唯一评分写回入口，默认对双站开放（可通过 `ANIMEWALLPAPER_K_API_WRITE=0` 切只读）；Yande.re 登录仅需单次 `/user/check.json`（支持 0 收藏账号），单图个人评分观测精简为 Yande.re 1–2 次、Konachan 4 次互斥查询。旧 `AccountVote`/`SyncHistory`、`account-write` 特性及 7 条零调用远程收藏镜像扫描命令已退役；详情内联同步按钮负责未决提交的只读核验与单次补交，同步队列在触及容量上限时亦会淘汰最旧终态记录（`confirmed`/`conflict`/`failed`）保留最近 200 条，防止冲突长期占满阻塞新写回。

### 持久会话与账号生命周期

- 两站仅各持一个活动账号，按 `(site, remote_user_id)` 隔离状态、镜像、同步队列、锁与钱包作用域（数据目录 SHA-256 绑定）。
- 两站均通过 `login_persistence.rs` 与系统凭据库（Linux Secret Service／`secret-tool`，Windows Credential Manager `CredReadW`/`CredWriteW`）保存记住的凭据，凭据经管道传输并在内存清零，不降级明文。Konachan 浏览器 Session 仅在通过 `EnableCookieEncryption=enabled`＋异步 `os_crypt_async`（Linux 限 `v11` 真密钥环，Windows 核验 DPAPI `v10`/App-Bound `v20` 密文与解密回环）＋私有目录＋非恢复副本门控时，持久化至 `profile/webpage-profiles/konachan/` 以在有效期内免重复挑战；弱后端（Linux `v10`/不可用）自动退回内存。
- 启动按需检查当前站点，切入 Konachan 或打开账号面板时经隐藏静默预热后最多自动重认证一次并核对稳定远端 ID；遇挑战或网络失败保留钱包条目但不授予许可，验证通过后自动恢复，用户亦可经 `restore_account_login` 手动重试。明确退出先撤权并持久禁用自动恢复再清钱包与本站浏览器状态，清理失败不复活旧账号，也不影响另一站或本地数据。

## 关键子系统约定

### 发现列表复用与显示设置（2026-11-06）

- 显示设置（主题、密度、显示信息与 `glass` 磨砂开关）走短事务 `save_display` 与读回核对，由 SQLite 迁移 22 持久化；系统减少透明／减少动态偏好优先。
- [discovery-cache.ts](../src/lib/discovery-cache.ts) 缓存本次运行内公开热门／最新的列表快照（最多 4 份、5 分钟不续期，按站点／分级／连接／周期隔离），复用 [resources/navigation.rs](../backend/src/resources/navigation.rs) 的 24 份快照（每份最多 240 图）与 `restore_navigation(preserve)`，每次恢复均重签资源许可。刷新、清缓存、账号变更与验证恢复使对应代次失效。

### 搜索回显、我的标签与浏览导航

- [search-syntax.ts](../src/lib/search-syntax.ts) 将完整已应用 `SearchSpec` 规范回显到单行搜索框并与筛选表单双向同步；`browseMode()` 仅将无附加条件的默认列表标为热门／最新／随机。
- 「我的标签」复用 `saved_searches`（最多 20 条）：单标签跨站并在当前站应用，组合条件按原站点恢复，打开均沿用当前全局分级。前进／后退栈各保留 10 步，支持列表与标签页间恢复位置。

### 高清预览、缓存、下载与长期数据维护

- **图片缓存与预取**：内存 LRU 独立缓存已校验高清正文（8 张／64 MiB）；预览与高清共用 `previews-v1` 磁盘 LRU 缓存（默认 5 GiB，设置可调 1–100 GiB，最多 65536 条，独占锁校验迁移），缓存写入走有界后台线程。详情就绪后低优先级预取后续最多 3 张合规高清（限 8 MiB／8 Mi 像素），列表维持 5 页窗口并在页边界合并补页。
- **下载与淘汰**：变体预算为预览 512 KiB、Sample 8 MiB（单边 4096／16 Mi 像素）、专用 JPEG 20 MiB（单边 4096／16 Mi 像素）、JPEG／PNG 原图 100 MiB（查看另限单边 16384／32 Mi 像素）；下载使用独占临时文件、完整校验与不覆盖提交，重启暂停并核验。新建下载保留最近 500 条可信完成记录并另留 500 条上限容纳活动／暂停／失败记录（共 1000），同步队列接近 800 条时先淘汰旧 `confirmed` 至 200 条，触及 1000／10000 硬上限时进一步淘汰最旧终态记录（`confirmed`/`conflict`/`failed`）至 200 条，均保留文件、收藏、活动／未决与其他账号记录；取消本地收藏同事务清理仅供收藏使用的孤立元数据。
- **数据与安全不变式**：Post 以 `(site, post_id)` 标识；`content_rating`、`aggregate_score`、`my_vote` 分开建模，投稿者不等同画师；本地 64 位整数在 IPC 复用 [local-integer.ts](../src/lib/local-integer.ts)；启动单实例锁、预检、快照与独立恢复副本见[升级与恢复](UPGRADE_RECOVERY.md)。

<a id="103-扩展边界准备"></a>
> 历史演进细节（1.0.2–1.0.4 迁移过程及 D1–D6 原文）保留在 Git 历史与[历史快照](history/README.md)，不再在此页重复。
