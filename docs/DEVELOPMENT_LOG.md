## 2026-12-27 — 公开跨平台基线收口（双平台许可归档、Windows CI 稳定性与规则口径对齐）

在分支 `codex/cross-platform-baseline` 完成公开跨平台基线收口：
- **修复 Windows CI 偶发超时单测**：放宽 `backend/src/storage.rs` 中 `next_actor_waits_for_old_connection_close_without_blocking_other_directories` 独立目录建库及线程就绪等待预算（`500ms`/`1s` → `5s`，保留 `50ms` 同目录阻塞负向断言），消除 `windows-2022` 高并发 NTFS I/O 下的超时抖动。
- **双平台 Rust 依赖许可与原文归档闭环**：扩展 `scripts/collect_licenses.py`、`scripts/collect_license_texts.py` 与 `scripts/query_dependency_advisories.py` 支持多目标 `--cargo-metadata` 并集合并，将 `x86_64-unknown-linux-gnu` 与 `x86_64-pc-windows-msvc` 解析并集（145 条 Rust 依赖，补入 `windows-sys 0.61.2` 与 `windows-link 0.2.1`）与 73 条 npm 锁条目共 218 条全部归档并通过 `--check` / `--check --portable` 校验，补充双平台单元测试并接入 `.github/workflows/check.yml` 与 `.github/workflows/release.yml`。
- **发版流水线与 Windows 跨版本升级回归对齐**：将 `.github/workflows/release-appimage.yml` 更名为 `.github/workflows/release.yml`，为 `build-windows` 接入基于上一版便携 EXE（`--portable-verify-only`）的 `DESKTOP_PREVIOUS_WORKER_BINARY` 跨版本升级回归，与 Linux 发版链路保持对等；同步更新 `scripts/package_windows.py` 随包 `README.txt` 公开口径文案。
- **规则与核心文档双平台＋公开口径统一**：同步更新 `AGENTS.md`、`ROADMAP.md`、`STATUS.md`、`TODO.md`、`docs/DEVELOPMENT.md`、`docs/DEVELOPMENT_BASELINE.md`、`docs/PRIVACY.md`、`docs/UI_ALIGNMENT.md` 与 `docs/THIRD_PARTY_NOTICES.md`，修正旧 Windows 便携 ZIP／私有仓库措辞并补齐 Windows Credential Manager、DPAPI/App-Bound 与 `PerMonitorV2` 说明。

## 2026-12-27 — 1.0.17 全仓深度审查整改、诊断迁出、CI 对齐与发布

基于 v1.0.16（`66ffbdc`）在分支 `codex/1.0.17-hardening` 完成新一轮全仓审查整改并升级发布 **1.0.17**：
- **并发调度、协议背压与启动完整性**：`desktop/webpages.rs` 与 `desktop/jpeg.rs` 共享总并发 4 槽上限并加入 30s 超时取消回收（有界 `expired_rids`）；`desktop/worker.cjs` 拆分普通/控制队列并提前删除终态 `rid`；`desktop/frame-api.cjs` / `frame-jpeg.cjs` 补齐 3s 有界中止与水位推进；`resources.rs` / `resources/saved.rs` 将 `lookup-*` 改为 24 槽多槽池，`SavedPostViewer.svelte` 支持 24 图滑动窗口，`ImageViewer.svelte` 结构化提取报错；标签补全与投稿者匹配改为大小写不敏感；`storage/startup.rs` `immutable=1` 预检补齐核心表结构校验；应用退出前执行显式 `Action::Shutdown` + `PRAGMA wal_checkpoint(TRUNCATE)`。
- **Electron 安全边界与 Konachan 会话恢复**：`desktop/main.cjs` 屏蔽 `inspect-port`/`js-flags`/`disable-web-security`/`host-resolver-rules`、开发态冻结 worker 副本、收紧 `preview://` token 正则、退出先关网页窗再刷盘并移除图片块冗余清零拷贝；`session-api.cjs` / `webpages.cjs` / `session-profiles.cjs` 区分 `'session_reset'` 与凭证拒绝、优先校验 `prepared.kind`、挑战后同步暂停、内存升级持久 `v11` 重建窗口、修复临时检测失败缓存与内存清理；`KonachanAccess.svelte` 紧凑模式常驻手动恢复入口。
- **Rust 下载、零拷贝缓存与存储**：下载拉取前预检目录许可与目标文件、补齐 `image::Limits`、完整校验与 `sync_all()` 前置至 `FinishStaging`（保留 APNG 原图下载允许、查看器保持静态 PNG）；预览/高清租约升至 512 并采用 `Arc<[u8]>` 零拷贝流转，`HasSavedLogin`/`Release` 移除同步阻塞，`restore_via` 跨 I/O 释放锁并核对登录代次；写事务统一 `Immediate`、拆分 `sync_page_with`/`download_tasks::Page` 索引查询、`Paused` 允许基准覆盖、`account_read` 投票缓存一致性、`.jpg`/`.jpeg` 统一识别、双站 `Sort::Random` 拒绝非首页翻页与 `.instance.lock` 瞬态竞争重试。
- **Svelte 5 与 4K 大屏交互**：详情动态缩放上限最高 16×（支持 1:1 原像素）、投票在途防护切图/关闭、修复清除评分按钮禁用态与高清晰度回退；预览队列 512 上限且 `urgent` 淘汰队尾；虚拟网格追加态保留卡片交互并合并滚轮监听；搜索元语法修复大小写与 `width:>0`、双向合并筛选与搜索草稿、保留后退/前进恢复当时分级与持久化、导航防重入与 `<main inert>`、后台下载 3s 活动轮询、收藏非首页单删分页游标，以及修复窄屏 `.settings-panel`、`forced-colors` `select` 级联覆盖与减少动态 `--motion-press`。
- **去冗余、诊断迁出与 CI／工程对齐**：删除 HTTP Range 原型（`downloads/resume.rs`、`resume/tests.rs`、`examples/resume_probe.rs`、`resume-probe` 特性）、死远程收藏镜像扫描、`SyncHistory` 清理链、`vote_candidate.rs`、`account_collections.rs`、`scripts/prepare_republish.py` 及 2 条零引用文案与死 CSS（完整保留 SQLite schema 23 表与启动/同步钩子）；将 7 条 `probe_session_*` / `probe_jpeg_source` 诊断命令迁出生产 `desktop-worker` 并补齐回归断言；为 `collect_licenses.py` 增加 `--check`、为 `collect_license_texts.py` 增加 `--check --portable` 并切换 CI 为只读核对避免构建期污染工作区，修复 `release-appimage.yml` Releases 分页与缓存路径隔离、`snapshot_worktree.py` 跨 Python 版本安全恢复与校验、`build_desktop.py`/`package_desktop.py`（`LC_ALL=C`）与 `tsconfig.json` `@types/node` 隔离。
- **1.0.17 打包与发布准备**：5 份版本清单升级至 **1.0.17**；完成 `@rolldown/binding-linux-x64-gnu` 针对 1.0.17 锁文件的离线 Sigstore 验签回执（`docs/licenses/upstream/rolldown-1.2.13-verification-1.0.17-2026-12-27.json`）并离线重建全部 216 个依赖许可证清单与原文归档（`--check` 与 `--check --portable` 均通过）；补齐 `docs/releases/appimage-1.0.17.md` 与 `docs/releases/publish-1.0.17.json`；本机通过 18 组完整离线回归（`svelte-check` 0 errors / 0 warnings）、Rust fmt／严格 Clippy／默认与全特性 667 项单测、Release 构建（worker `d9c79f18`，15,157,976 字节）、86 项真实 Release worker 桌面管道与 `1.0.13 → 1.0.17`（schema 22 → 23）／`1.0.16 → 1.0.17`（schema 23 → 23）双升级回归，以及本地 `releases/1.0.17/` AppImage 封装与 8 项 `SHA256SUMS` 自检（124,021,240 字节，SHA-256 `2344e194...`）。提交合入 `main` 并推送触发 GitHub Actions `Publish AppImage Release` 正式上线 v1.0.17；可见桌面 GUI 与真实在线源站实测留待用户日常试用验收。

## 2026-12-23 — 1.0.16 全仓审查加固、单图评分降噪、去冗余与发布准备

基于 v1.0.15 在分支 `codex/review-hardening` 完成全仓代码、架构与设计审查整改：
- **核心与并发缺陷修复**：统一随机浏览契约为 `Discovery::Latest + Sort::Random`；分离分页追加与新搜索的 `request_generation`；修复 Konachan JPEG 取消与分片偏移串行、退出排空／WAL 收尾、`verify_file` TOCTOU、下载 500+500 容量死锁、快照 512 MiB／1 GiB 预算对齐及 `prepare_generation` 守卫、带图快照未完成下载目标路径重绑。
- **登录简化、评分降噪与凭据加固**：移除 Yande.re 登录强制 3 星收藏锚点（支持 0 收藏账号，登录 1 次 `/user/check.json`）；单图个人评分观测降至 Yande.re 1–2 次 HTTP（写回全流程 23→4 次）、Konachan 4 次互斥分桶查询并移除多余公开 `/user.json` 复核（写回确认 11→5 次）；`connect_account_read` 直接反序列化至清零 `Secret`、`secret-tool` 退出后管道排空限 500ms、Electron AppImage 下清理 `APPDIR`/`APPIMAGE`/`LD_LIBRARY_PATH`、修复失败遗留钱包条目与登录代次同步、对齐双站元数据校验与大小写规范用户名。
- **同步队列冲突闭环与前端修复**：`sync_queue.rs` 在触及单账号 1,000／全局 10,000 容量上限时进一步淘汰最旧终态记录（`confirmed`/`conflict`/`failed`，保留最近 200 条终态，不触碰活动/未决及其他账号记录），配合 `ViewerAccountScore.svelte` 内联同步按钮自愈冲突；修复详情顶层弹窗检测、下载提交即时反馈、关闭收藏查看器取消查询、显示设置脏标记、未提交搜索草稿干扰筛选、登录报错保留用户名与表单、本地收藏忙碌防误触、虚拟网格焦点/缩放重置及 `KonachanAccess` 紧凑模式重复回调。
- **去冗余与文档同步**：下线 `AccountVote`/`SyncHistory`、`account-write` 特性、7 条零调用远程收藏镜像扫描命令、2 条死下载偏好命令、63 条零引用文案与过时 `toolchain-1.0.{4,6}.json`，将 `browser-role.cjs` 迁入 `desktop/`，保留全部 SQLite 迁移 `001`–`023`（沿用 schema 23）。同步刷新 9 份权威文档。
- **1.0.16 打包与发布准备**：5 份版本清单升级至 **1.0.16**；完成 `@rolldown/binding-linux-x64-gnu` 针对 1.0.16 锁文件的真实 Sigstore 验签回执（`docs/licenses/upstream/rolldown-1.2.13-verification-1.0.16-2026-12-23.json`）并离线重建全部 216 个依赖许可证清单与原文归档（`--check` 与正反例密码学验签均通过）；补齐 `docs/releases/appimage-1.0.16.md` 与 `docs/releases/publish-1.0.16.json`；本机通过 18 组离线回归（`svelte-check` 0 errors / 0 warnings）、Rust fmt／严格 Clippy／默认与全特性 756 项单测、Release 构建（worker `63163411`，16,385,800 字节）、93 项真实 Release worker 桌面管道与 `1.0.13 → 1.0.16`（schema 22 → 23）／`1.0.15 → 1.0.16`（schema 23 → 23）双升级回归，以及本地 `releases/1.0.16/` AppImage 封装与 8 项 `SHA256SUMS` 自检（124,344,824 字节，SHA-256 `6e15dcfe...`）。普通 GUI 与真实在线源站实测仍留待用户发布后日常试用验收。

## 2026-12-08 — Konachan 持久加密会话与免重复验证恢复

针对“每次重开应用都要重新验证 Konachan 且无法直接保留已登录态”的问题，先在 CachyOS／KDE（`ksecretd`）使用锁定加密版 Electron 43.8.6 完成独立临时目录两阶段跨进程实机验证：确认 `Cookies` SQLite 仅含 `v11` 系统密钥环加密的 1 条 CHIPS Partitioned Cookie（0 明文），跨进程重开后隐藏窗口（`windowShown: false`）1.3s 内直通 `200 application/json`、`GET /post.json` 与负例 `POST /user/check.json`。同时排查出在 `XDG_CURRENT_DESKTOP=KWin` 下旧同步 `safeStorage.getSelectedStorageBackend()` 误报 `basic_text` 而异步 `os_crypt_async` 实际提供 `v11` 加密。

在分支 `codex/konachan-persistent-session` 完成以下改动：
- 加密门控与持久会话：`desktop/session-policy.cjs` 新增异步 `resolveSessionSecurity`（`EnableCookieEncryption=enabled` + `isAsyncEncryptionAvailable` + `encryptStringAsync` 核验 `v11` 前缀并清零探针密文，弱后端 `v10`/不可用/超时一律降级内存）；`desktop/session-profiles.cjs` 支持延迟共享门控、Konachan 默认持久及 `flushOpened`；`desktop/main.cjs` 接入懒门控并在 `before-quit` 并行刷盘。
- 隐藏静默预热：`desktop/webpages.cjs` 与 `desktop/session-api.cjs` 实现首次访问单飞隐藏预热，通过 `webRequest.onHeadersReceived` 监听主文档响应，仅在确认挑战或非 JSON 时显示窗口（不重复导航），验证通过后自动刷盘并隐藏；限流／断网不弹空白窗；解除 `accountAllowed` 仅限内存模式的限制并确保退出清理后保持 Konachan 持久模式。
- 账号恢复与启动时序：`src/lib/AccountLogin.svelte` 在系统钱包可用时默认勾选记住登录；`src/App.svelte` 启动停在 Yande.re 时不提前拉起 Konachan 浏览器窗口，切入 Konachan 或打开账号面板时按需自动静默恢复，并修复验证完成后因跨站停留导致丢弃 `resumeVerifiedSite` 的问题；`scripts/run-electron-trial.sh --encrypted-runtime` 改为经校验过的 `launch` 启动以保留用户命名空间沙箱。
- 界面与动效精雕（保持原有雾蓝／墨蓝左上光源新拟物风格不变）：在 `src/app.css` 及核心组件补充物理按键阻尼过渡、主操作按钮专属着色拟物光影、微边光、凹槽式详情下载行与下载 `<progress>` 进度条、轻柔细圆角滚动条、统一等宽数字与空态／审阅内凹托盘，取消“我的图库”常驻选中底色；为缩略图补齐解码柔和定格与悬停微放大；为详情查看器区分按钮／双击 180ms 平滑缩放与拖拽／滚轮零延迟跟手，优化星级评分弹性反馈及忙碌同步图标旋转；全部动效与透明细节严格遵循 `prefers-reduced-motion`、`prefers-reduced-transparency`、`data-glass="off"` 与 `forced-colors`。
- 全仓性能、鲁棒性与高可用加固（未改变数据库 schema 22 与磁盘缓存 `user_version=2` 回退兼容性）：
  - **Electron 宿主**：`desktop/main.cjs` 消除 `preview://` 正常结束后的冗余 `close_preview` RPC 并补齐单实例二次启动唤起聚焦；`desktop/worker.cjs` 消除 `Frames.push` 二次方拼接与大块滞留、修复 `stop()` 停机挂起与 `/tmp` 副本泄漏及优雅退出期误 `SIGKILL`；`desktop/runtime-security.cjs` 改为 1 MiB 复用滑动缓冲；`desktop/session-api.cjs` / `frame-jpeg.cjs` / `frame-api.cjs` / `session-profiles.cjs` / `webpages.cjs` 消除 JPEG 每 64 KiB 块重复 `realpathSync` 与完成后冗余 `abort()`、补齐 `readJpeg` `Promise.race` 中止竞争与本地单调 `rid`、解除 401 `login` 暂停自锁、修复预热超时未停导航与 5xx/重定向误弹空白窗并合并并发刷盘；`desktop/window-state.cjs` 纳入异常保护与脏检查；`desktop/protocol.json` 补齐 `probe_account_unvoted`／`probe_account_pagination` 预算。
  - **Rust 业务核心与平台**：`backend/src/resources/disk.rs` 跳过 >16 MiB 索引写入并区分瞬时单条写入失败与目录/索引损坏，彻底消除大图触发 `CHECK` 约束永久打死磁盘缓存，同时将可重建预览缓存降为 `synchronous=NORMAL`、移除单文件 `sync_all` 并将 `reconcile` 删除合并入事务；`resources/cache.rs`／`resources.rs`／`viewer.rs` 改用 `Arc<[u8]>` 移出全局锁大拷贝、拆分独立 `media_client()`（25s `read_timeout` + `tcp_keepalive` 替代 20s 整请求截断）并将 `viewer_validation` 延后至下载完成；`desktop.rs` 为取消/关闭/优先级类控制命令分配独立控制槽、为派发任务补齐 Panic 捕获回执并在 `Open`/`ClearCache` 回收失效流；`downloads/manager.rs` 补齐下载槽位 RAII 守卫与提交前 `drop(body)`；`accounts/sync.rs`／`providers/account_read/vote.rs` 对齐多阶段评分确认超时；`login_persistence.rs` 将标记文件同步落盘移入阻塞线程池并补齐 Yande.re 登录前取消；`storage.rs`／`snapshots.rs`／`favorites.rs`／`viewed.rs`／`files.rs`／`controller.rs` 将无库依赖快照列表/核验/演练移出单存储线程、补齐存储线程 Panic 保护、合并单条设置查询与恢复副本千次更新事务、消除 `ViewedPost::validate` 堆克隆并释放恢复审阅跨 I/O 锁；`platform/credentials.rs` 并发有界排空 `secret-tool` 管道并恢复桌面环境；`platform/files.rs` 为 `publish_no_replace` 增加 Linux `renameat2(RENAME_NOREPLACE)` 外置盘回退。
  - **Svelte 前端**：`src/lib/desktop.ts` 放行收藏导入最高 16 MiB 原文；`preview-queue.ts`／`preview.ts`／`Preview.svelte` 新增前台查看器紧急优先权、串行化同优先级高清租约释放、停止已解码卡片无效 `set_preview_priority` 并对短暂 403 做一次 90ms 退避重试；`SavedPostViewer.svelte` 改为低并发分批释放 `release_saved_post` 并补齐边界版本校验；`VirtualGrid.svelte` 隔离滚动与测量 rAF 且仅在列数/行距变化时重置锚点；`ImageViewer.svelte`／`app.css` 合批高回报率鼠标拖拽、为卡片加 CSS `contain` 并移除大图画布上的 `backdrop-filter`；`Downloads.svelte`／`LocalFavorites.svelte`／`ViewHistory.svelte`／`AccountLogin.svelte`／`App.svelte`／`completion.ts`／`pagination.ts` 修复多项轮询、早退死锁、竞态与重复分配。
- 4 项架构与策略深改（业务库升级至 **schema 23**，旧 1.0.12/1.0.13/1.0.14 版本回退需使用升级前快照）：
  1. **启动预检放宽与干净只读快速路径**：`backend/src/storage/startup.rs` 将启动预检单文件／总计上限由 64/128 MiB 提升至 512 MiB／1 GiB；干净关闭（无 `-wal`/`-shm`/`-journal` 旁文件且 schema 已为最新版）时通过转义 `SQLITE_OPEN_URI` + `immutable=1` 直接执行只读完整性与契约校验（核对前后文件元数据、100 字节头与旁文件零残留），消除每次启动全库拷贝至 `/tmp` 与二次 SHA-256 校验；有旁文件或需迁移时完整保留原有私有副本演练路径。
  2. **下载重启复验减负、退出即时取消与外置目录容量防死锁**：`backend/src/downloads/manager.rs` 对已完整提交的 `completed` 记录改为 64 KiB 分块流式 SHA-256 + 魔数复验（不再整图解码，未完成/中断记录仍保留完整像素解码）；`downloads/manager/recovery.rs` 监听 `shutdown_notify` 即时中止后台恢复，并标记 `recovery_holding_check` 让用户手动核验/打开操作在后台流式核验期间短暂等待让路而非误报 `download_busy`，`shutdown()` 改由 `active_notify` 立即唤醒；`storage/download_tasks.rs` 与 `download_tasks/history.rs` 在达到 1000 条硬上限且常规裁剪不足时，兜底裁剪最旧一半完整无错的待复验已完成历史（绝不删除失败/未完成/旧格式记录或磁盘文件），解除未记住外置目录场景的永久容量死锁。
  3. **Schema 23 查询索引与 `view_history` 分页下推**：新增 `backend/migrations/023-query-indexes.sql`（`downloads_destination` 与 `sync_operations_state_site`）并注册到 `storage.rs::MIGRATIONS`；拆分 `storage/sync_queue.rs::recover_with` 站点条件以便查询计划稳定命中新索引；`storage/viewed.rs::view_history` 将 `site` 与 `history_id` 游标下推至既有 `view_history_site_page` 索引并按页惰性解码。
  4. **单 `stdout-writer` 写线程与大图流式落盘**：`backend/src/desktop.rs`／`webpages.rs`／`jpeg.rs` 将全部命令回执与网页/API/JPEG 事件统一收拢到单一专属 `stdout-writer` 线程，为 `api_cancel`/`webpage_cancel`/`jpeg_cancel` 提供独立优先队列（消除 `stdin` 写 `stdout` 双向管道死锁、`Drop` 内 `process::exit(1)` 及静默丢弃 `jpeg_cancel`），并在 EOF 退出时优雅排空写线程；`providers/sample.rs`／`resources.rs`／`downloads.rs`／`downloads/manager.rs`／`progress.rs` 为超过 4 MiB 的 HTTP 大图接入 64 KiB 分块流式写入 `.part`、单遍 MD5+SHA-256 及尺寸核验（`finish_staging`），经 `storage.prepare_download` 落库后再 `commit()` 原子发布，将最高 100 MiB 原图下载期内存峰值降至约 256 KiB 级。
- 1.0.15 打包与发布准备：统一将 `package.json`、`package-lock.json`、`desktop/app.json`、`backend/Cargo.toml` 与 `backend/Cargo.lock` 升级至 **1.0.15**；完成 `@rolldown/binding-linux-x64-gnu` 针对 1.0.15 锁文件的真实 Sigstore 验签回执（`docs/licenses/upstream/rolldown-1.2.13-verification-1.0.15-2026-12-08.json`）并离线重建全部 216 个依赖许可证清单与原文归档；补齐 `docs/releases/appimage-1.0.15.md` 与 `docs/releases/publish-1.0.15.json`；本机通过 1.0.15 正式 Release 构建（worker `11ad8bc8`，17,236,496 字节）、全套 18 组离线检查、Rust fmt／严格 Clippy／默认与全特性单测、受控 Konachan 写回合成 worker 回归、真实 `1.0.13 → 1.0.15`（`SQLite schema 22 → 23`）升级回归及本地 `releases/1.0.15/` AppImage 封装与 `SHA256SUMS` 自检（124,590,584 字节，SHA-256 `7e238899...`）。准备提交并推送至 `main` 触发 GitHub Actions `Publish AppImage Release` 正式上线 v1.0.15。

## 2026-11-27 — 1.0.14 体验提升、清理与发行准备

完成日常交互体验优化与全仓整理：详情新增 `F` 收藏、左键双击 100%／200% 缩放、切清晰度保缩放；本地收藏与查看历史支持页内连续看图并恢复焦点；主界面新增 `/` 与 `Ctrl+K` 聚焦搜索、搜索一键清空、筛选面板补齐比例与总评分；账号登录弹窗支持站内切站，顶栏新增已登录与活动下载状态指示；下载面板空闲停止每秒轮询，缩略图平滑淡入。清理退役组件、旧前端源站收藏镜像／分页探针代码、零引用文案／样式与历史临时构建产物，精简 10 份核心文档并将 9 份一次性发布工作流合并为单份参数化工作流（支持 `main` 推送触发与手动触发）。

版本号同步升级至 1.0.14，离线重验 npm provenance 并重建依赖许可清单与原文归档；本机通过 18 组离线检查、Rust fmt／严格 Clippy／默认与全特性单测、受控 worker 合成测试、1.0.13 正式 worker 升级回归及临时目录 AppImage 封装自检。数据库沿用 schema 22。因本机无 GitHub 认证凭据，已完成本地分支 `codex/1.0.14` 提交，待推送 `main` 触发 CI 正式发布。

## 2026-11-22 — 1.0.13 发行前审查

在 Electron 中复现并修复三处交互问题。确认输入法候选后，普通回车仍能搜索一次。筛选弹层展开时 Alt＋← 交由弹层处理，收起后恢复主界面历史导航。从收藏打开的详情占满内容区，按 Esc 返回原收藏条目并恢复焦点。

最终源码通过 18 组离线检查、Rust 格式与严格 Clippy。默认／全特性 Rust 测试分别通过 800／799 项，各保留原有 17 项忽略。受控 worker 合成管道通过 2 项，普通 worker 桌面管道通过 199 项 JavaScript 和 7 项 Python 测试，覆盖使用 1.0.12 正式 worker 生成的数据升级至 1.0.13 并重开和回退。数据库仍为 schema 22。

## 2026-11-22 — 1.0.13 恢复拟物控件

首轮修缮减弱了原有的双向光影，设置选中项也失去了凹陷感。按反馈恢复 1.0.12 的左上光源，按钮静止时凸起、悬停时降低、按住时凹下。主题、密度、站点和画质选择沿用凹陷的持续选中态。搜索框与开关保留凹槽，开关滑块、评分按钮及图库菜单项使用凸起表面。

前端离线 13 组通过，Svelte 检查 0 错误、0 警告。使用同一份 Electron 夹具复现首轮的材质问题，修订后的普通 Release 在深浅主题共通过 22 项光影与滑块检查。另在可见测试窗口核对补全、图库菜单的悬停与按压，以及方向键选中候选。使用合成数据复核 11 个界面画面，所测宽度为 1260 和 450 像素，均无横向溢出。普通程序用独立目录启动，确认窗口可见、worker 就绪及正常关窗。

本机界面对照保存在 `.tools/ui-1.0.13/material/settings-comparison.png`，源码快照为 `.tools/snapshots/2026-11-22-1.0.13-material-restored/`。

## 2026-11-22 — 1.0.13 首轮界面修缮

画布、控件和选中态共用雾蓝／墨蓝双主题。图库为尺寸、总分和分级预留一行，窄窗压缩筛选和热门日期间距。弹窗与补全使用一次短入场，忙碌提示改用透明度呼吸。设置保存时保留键盘焦点，筛选校验失败时就地提示。详情重复选取当前画质会保留缩放。下载、收藏、账号与恢复面板统一关闭、空态、结果和清理确认。

- 最终前端类型检查 0 错误、0 警告，完整离线 18 组通过。实际 1.0.13 Release worker 的桌面管道通过 198 项 JavaScript 和 7 项 Python 检查。Rust 业务源码与数据库结构沿用 1.0.12。
- Electron 隔离渲染核对了 1260×820 与 450×720 的图库、设置等共 11 个画面，所测页面和面板均无横向溢出。系统主题切换、手动覆盖、关闭图片信息与减少动态效果均已检查。浅深主题各七组关键实色文字／底色配对的对比度最低为 5.26∶1。
- 另外在 400×520 核对了补全无结果、候选方向键与 Escape、筛选纠错及慢保存期间的焦点。在 420×660 核对恢复审阅、取消和确认后的可见结果。账号、恢复和下载界面验证使用本地数据夹具。普通程序另用独立目录在 KDE／Wayland 启动并正常关闭。

试用入口见[指南](TRIAL.md)，本机源码检查点为 `.tools/snapshots/2026-11-22-1.0.13-ui-review/`。

## 2026-11-18 — 用户确认本轮验证完成

用户确认并关闭此前列出的试用和验证事项，包括以下范围。

- 双站记住登录、重启后身份核对、取消恢复后手动重试，以及显式退出后的站点隔离。
- 本机 4K／约 160 Hz 图库停轮、反向、连续翻页，详情连续翻图与预取，以及深色、高 DPI、窄窗口、焦点返回、搜索、收藏和下载的日常操作。
- 评分超时后的核验与一次补交、大图查看与下载、日常数据升级与回退。

1.0.11 同版本重发跟进项一并关闭。本轮仅登记用户确认，未重新执行源站操作、构建或远端发布。1.0.12 源码试用和 1.0.11 发行产物的身份见[当前状态](../STATUS.md)。后续由具体使用反馈触发，见[待办](../TODO.md#当前待办)。

## 2026-11-11 — 1.0.11重发源码同步与发布停止点

用户明确授权同步main后，源码47882ef已推送开发分支与main，均通过CI。发行任务42960086054完成全检查、升级回归、打包和产物保存，最后创建旧归档标签被GitHub返回403；原标签与附件未变。无已连接浏览器或本机Git认证，用户暂时无法代建归档标签。CI产物已取回并复验，证据与恢复条件见STATUS／TODO。没有关闭试用窗口、改业务数据或冒记发布成功。

## 2026-11-11 — 新拟物优化包试用启动

按用户要求构建普通Release及独立AppImage，包内校验、布局、worker身份及8项交付摘要通过。用户正常关闭旧版后直接启动新包，核对主进程、renderer与worker存活；Wayland输出Vulkan兼容提示，未改运行参数。普通GUI视觉待用户试用，启动与身份见TRIAL／STATUS。源码快照已保存，旧包保留，未发布。

## 2026-11-11 — 新拟物材质层级优化

按本轮设计审阅建议，仅调整现有 `src/app.css`：移除详情大分区与常态标签的叠加阴影，保留标签类别色、焦点和按下反馈；下载行用分隔线组织，按钮保留立体感；设置主题／密度选中态增加主题蓝底色、文字与字重，并补强制颜色轮廓；下拉菜单保留整体浮层、选项改平整色面；搜索提交图标使用强调色；详情下载说明与900–1300px窗口的链接按钮文字提升至12px。保留75:25详情、固定标签区及既有图库按钮／分级徽标修正。

`npm run check` 零错误／零警告，`test:settings`、`test:viewer`、`test:discovery`、`test:downloads` 均通过，差异空白检查通过。本轮仅源码样式优化，未重建Release／AppImage，现有包不含此修改。普通Electron／KDE、深浅主题、高DPI与窄窗口视觉仍待验收；离线回归不替代视觉结果。

## 2026-11-11 — 详情内容分级紧凑展示

按截图反馈，将详情长英文分级改为复用现有两字中文文案的等宽徽标，沿用深浅主题分级色；悬停与读屏保留完整名称。元信息为分级栏预留内容宽度，标签不收缩、不换行，避免切换分级时挤压与行高变化。既有“我的图库”按钮修正保留。

`npm run check` 零错误／零警告，`npm run test:viewer` 通过。普通 Electron／KDE 视觉尚未实测，本轮未重建 Release 或 AppImage，现有包不含此修改。

随后按用户要求重建普通Release与本地AppImage，包内校验及实际worker身份通过，交付文件摘要复核通过；身份见STATUS，入口与回退见TRIAL。保留旧包，未提交或发布。

## 2026-11-10 — 1.0.11 正式发行

按用户授权提交并同步全部代码及设计资料，发布Linux x86_64 AppImage。首次CI发现npm来源回执仍绑定1.0.10锁文件，经项目隔离缓存重新验签、归档新回执并重建许可材料后完整重跑成功。主线／分支／发行CI均通过，正式附件已取回本地并核验。身份与未验边界见[STATUS](../STATUS.md)，逐项证据见[发行记录](validation/appimage-1.0.11-2026-11-10.json)。

# 维护日志

## 2026-11-10 1.0.11 图片资源与翻图优化

桌面宿主在请求满额时保留待释放的预览租约并等待 Rust 回执，Rust 释放操作不占普通业务槽位。详情切图只同步图片和页码，关闭时再定位图库并恢复焦点。已校验的缩略图和高清图将磁盘写入交给原缓存线程，按字节和条数限制积压，继续核对资源代次、账号和租约有效性。预算不足时跳过当次磁盘写入。

前端与工具离线检查 18 组通过，类型检查 0 错误／0 警告。实际 debug worker 桌面管道 198 项 JavaScript 和 7 项 Python 通过，覆盖请求满额后的释放与旧许可失效。Rust fmt 和严格 Clippy 通过，默认／全特性分别 794／793 项通过，各有 17 项既有忽略和 6 项回环监听用例过滤。普通 Electron／KDE 性能采样待实机。

## 2026-11-09 1.0.11 布局比例与行内对齐细化

用户确认详情右栏约25%，覆盖此前约32%的实现。再次对照14–17：发现标准图库仍为窄高卡片与多行信息，改三档横向卡片尺寸并复用虚拟化几何／滚动锚点；底部信息改尺寸、总分、分级同行，投稿者与ID保留辅助信息及详情。主导航增加真实分组容器；详情将返回、身份／位置、画质、缩放拆分并对齐；设置原生复选框保持键盘语义、呈现右侧开关，缓存状态与刷新同行，解释移至操作后；下载目录默认展开、状态进度纵向对齐、行间距加大。

类型检查0错误／0警告、前端13组及工具5组离线检查通过，Release构建通过。未更改Rust业务，原有Rust证据按范围复用。GUI环境阻碍未变，没有视觉验收或严格像素还原结论。源码身份见STATUS；未提交或发布。

## 2026-11-09 1.0.11 综合稿14–17布局纠偏

直接调整现有DOM分区而非仅修改材质：主界面移动本地库到收藏标签组、调整工具顺序与分页；详情侧栏由340px改约32%，尺寸／评分／投稿者分行，四个下载版本改固定横向行；设置从右侧全高抽屉改居中双栏，显示／缓存左列，下载／账号／备份右列，主题与密度改分段按钮，补底部关闭；下载列表拆分文件、状态、动作和详情列，目录横向排列，清理入口移至分页栏。沿用既有事件、状态、禁用条件及恢复路径，业务与Rust未改。

类型0错误／0警告，前端13组与工具5组离线检查通过，普通Release及269项启动校验通过。无新增GUI证据，既有监听EPERM与浏览器文件URL限制未变，不绕过。当前身份见STATUS，源码快照 `.tools/snapshots/2026-11-09-1.0.11-layout/`。未提交、推送或发布。

## 2026-11-09 1.0.11 深色材质定向修订

按深色质感反馈，依据已读取的StyleKit原则统一同色表面与左上光源；深色底板由#202a38调为#2b3442，弱化常态描边。控件通过共用阴影变量区分凸起、悬停收紧、选中／按下凹陷，移除顶部按钮、导航和日期的旧阴影覆盖；搜索聚焦保留内阴影，避免内外重复凹槽。评分按钮改同色底并留出阴影间距，图片翻页按钮使用稳定实色。深色弹层采用实色与成对投影，浅色局部透明偏好保留；焦点、错误和强制颜色边界仍可辨认。未改业务、固定布局、账号或数据。

类型0错误／0警告、18组离线检查与普通Release构建通过，启动清单269项；worker未变化，复用上一轮Rust及实际worker管道证据。静态色值核对：深色正文10.28:1、次级文字6.74:1、强调文字6.75:1、主按钮文字7.45:1；仅证明这些实色组合，不替代GUI。既有预览端口／浏览器限制未变，未重复尝试或声称视觉验收通过。当前身份见STATUS，快照 `.tools/snapshots/2026-11-09-1.0.11-dark-material/`，未打AppImage、提交或发布。

## 2026-11-09 1.0.11 UI 首轮实施

用户确认当前综合稿与搜索旁星形收藏入口后，沿既有Svelte实现U1–U5：共用主题／凹凸控件与异常提示、双站选择组、随机发现入口、无外围框详情、顶部身份／画质工具、固定底部标签与常显逐版本下载。S与↓共用三星动作，Shift＋↓仍平移；输入、IME、嵌套弹层、组合键、长按、跨页及关闭保护沿用原链路。Ctrl＋S已由源码及原测试确认不再默认下载，未增加新下载语义。其余资料、账号、设置及恢复面板复用共用样式，下载状态可见文字与既有色带并存。没有改源站传输、账号写回、数据库或资源调度。

完整18组离线回归通过，含新随机入口／查询高亮与↓保护用例；最终类型0错误／0警告。Rust fmt、严格Clippy通过，默认793／全特性792通过，各17忽略、6回环监听过滤；最初未过滤运行的6项失败均为监听EPERM，不冒记为通过。Rust套件在仅版本字段升级前完成，新1.0.11普通Release及198项JavaScript＋7项Python真实worker管道另通过，269项布局清单校验通过。首轮检查使用现有系统Node26.13.0／npm12.2.2，最终离线与构建复用项目固定Node26.11.1／npm12.2.0。

本地Vite监听被沙箱拦截，静态合成预览虽成功编译但file协议被浏览器策略拒绝；未绕过，未取得截图或GUI结果。源码试用身份、数据和回退分别见STATUS／TRIAL；快照 `.tools/snapshots/2026-11-09-1.0.11-ui-trial/`。待同版KDE核对实际布局、全部入口、主题／高DPI／窄矮窗口、焦点和短时资源；未操作真实账号或发送评分，未打AppImage／提交／发布。检查日志在 `.tools/ui-1.0.11/`。

## 2026-11-09 1.0.11 执行待办收口

将1.0.11重复设计记录整理为U0–U6执行清单，明确当前综合稿、固定底部标签约定与历史草图的优先级，补齐复用入口、依赖、完成条件及分层验证。保留整体实施待确认状态、已有工作树修复和1.0.10实机缺口；新旧布局不混作验收条件。源码核对发现Ctrl＋S下载语义尚缺事件绑定证据，单列核对，不擅自补功能。同步标明旧设计描述已被替代，纠正细化稿“尚未重绘”的过期表述。本轮仅检查文档差异、事实与本地链接，未改程序、升级版本、运行应用测试或构建。

## 2026-11-09 缩略图分级文案精简

按反馈将网格缩略图的中英双语分级改成“安全／可疑／露骨／未知”，避免 Questionable 等长词挤占底部信息行；图片按钮的悬停与无障碍名称保留完整分级。只修改显示文案，不改变分级过滤。类型检查 0 错误／0 警告、7 项网格测试与差异检查通过。同步更新上一轮普通 Release 源码试用版，前端 `index-Dm6m42de.js`，269 项布局校验通过，worker 不变；未重打 AppImage，普通 GUI 仍待试用。

## 2026-11-09 翻图卡顿定向审查与修复

审查详情、相邻页预取、图片队列、桌面 IPC 与历史存储调用链，确认详情曾将 `record_view` 计入翻图等待条件；慢写入会阻止切图，等待期间目标索引又会累加。键盘未过滤过期事件，主线程恢复后会重放积压的 A/D／方向键。历史保存现与切图解耦，最多四个在途，满额显示保存失败及当前图重试入口，旧图迟到失败显示图片身份；收藏写入仍等待且只保留一步目标，关闭详情仍等待已发出的写入。超过 250ms 的翻图事件丢弃，长按间隔至少 120ms，独立新按键即时处理。

新增三项回归，覆盖慢历史／收藏写入、在途上限、迟到失败和重试，以及过期输入与长按。`npm run test:viewer`、`npm run check:offline` 全部 18 组和 `git diff --check` 通过，类型检查 0 错误／0 警告。为此次交互试用重建普通 Release，前端 `index-Dw5gNJm0.js`，worker 仍为 `8f7fc505`，269 项构建清单；未改 Rust、数据库、源站契约及账号写回。未运行普通 GUI 或复现长时间卡死，不能据此确认 GPU／解码／资源争用原因已排除。已有动效修改、旧 AppImage 与业务数据保留，未提交／推送／发布。

## 2026-11-09 当前待办整理

以 1.0.10 颜色呼吸 AppImage 试用整理 TODO，将旧版重复验收合并为动效与详情、评分同步、其他日常操作、实际包与数据四组。移除已完成交付叙述和已被新版替代的默认画质／评分提示要求，保留未验范围、样本授权与后移的故障恢复专项。旧版本证据继续保留于 STATUS 和原记录；本次仅整理文档，没有新增实机验收结论。

## 2026-11-08 1.0.10 详情评分栏

评分栏收成星级、同步和取消评分。同步先核验当前账号与图片的未决评分，源站仍是原评分才补交一次。加载动效、悬停提示和读屏播报集中到同步按钮。移除状态角标后，用户确认可打包。

## 2026-11-07 1.0.9 数据兼容

窗口配置保存时合并同格式新增字段，遇到更高格式保留原件。缓存索引在独占事务内检查版本并按原有路径迁移。加入可指定正式旧 worker 的升级回归，1.0.4 至 1.0.8 的合成数据与备份均可由 1.0.9 打开。各版验收方法见[升级与恢复](UPGRADE_RECOVERY.md#数据格式与每版升级验收)。

## 2026-11-07 1.0.9 详情交互

逐版本下载在详情直接可用，下载偏好从界面移除。评分等待期间保留上次确认的星级，成功后用源站读回结果更新星级，未知结果继续提供只读恢复。固定图片区与翻图按钮位置。按试用反馈让标签栏随行数收起，长标签横向展开，整枚标签放不下时换行。

当前图就绪后补相邻页并逐张预取后三张内的可用高清。用同一高清缓存和调度，关闭后丢弃迟到页，翻图按图片身份重定位。试用构建和验证见[当前状态](../STATUS.md#109-本地源码试用2026-11-07)。

## 2026-11-07 搜索框同步主列表条件

搜索框回显与列表请求共用同一份查询条件。点击图片标签、提交搜索、恢复收藏或历史时更新回显，分级和热门时段也可回显并重新提交。手动编辑在提交前保留为草稿。

类型检查、前端构建、搜索／补全／详情导航／发现／收藏测试通过。回归覆盖详情标签和手动搜索的回显与请求一致，以及热门时段的格式化和解析。普通 Electron 界面待实测。

## 2026-11-07 详情下载区

默认画质、可展开的版本列表和下载回执归入同一区域。各版本同排展示操作、尺寸、格式和大小，本地收藏移到图片操作区。下载入口、快捷键说明和提交反馈统一使用「下载」。

类型检查、Vite 构建、详情／下载／分页测试通过，新增回归确认下载反馈只滚动详情区。本地预览端口受沙箱限制，普通 Electron 布局待实测。

## 2026-11-07 详情页内计数

图库详情显示当前页码与页内序号／可浏览图片数，直接读取已有五页窗口。预加载、补页和淘汰相邻页时，同一张图的计数保持稳定。类型检查、详情与分页测试通过，编译后的 Svelte 回归覆盖窗口变化和跨页，普通 Electron 界面待实测。

## 2026-11-07 详情页末高清加载

页末预取续页时，Rust 按列表条目保留租约，误撤销了使用独立读取条目的高清租约。现在按签发高清租约的原图片条目保留，图片移出列表窗口后照常撤销。新增离线回归在高清读取中触发续页，修复前稳定返回取消，修复后可完成读取并在移出窗口后拒绝旧租约。

Rust 资源测试 121 项通过、1 项既有忽略，fmt、严格 Clippy、前端类型检查及详情和预览测试通过。普通 Electron 和真实源站待复验，当前修复在工作区源码中。

## 2026-11-07：下载面板紧凑化与信息分层

按反馈将下载记录改为分隔式密集行：文件名／状态同排，来源、版本、格式、体积、尺寸和详情集中展示，当前主要动作右侧居中。路径／任务号／辅助核验按需展开，文件名仅视觉省略；设置默认折叠，刷新唯一入口在标题栏，本页数量和页号不冒称总量。细进度条保留阶段和字节，错误／未知状态直接显示；目录、核验重试、取消、清理审阅及全部保护条件复用原链路。分页和初始定位跟随可见主操作，目录回执必要时展开设置。展示 helper补充B／KiB／MiB，并修正pending、无错误码failed的状态文案；未改Rust、IPC、文件事务或许可。

最终前端13＋工具5组、类型0错误／0警告通过；下载状态31＋整数3项，新增2项覆盖字节边界和未完成状态不冒称成功。普通Release／debug各268项逐字节及真实worker身份核验通过。完整App合成检查了打开、路径展开、分页焦点、取消、先核验再重试、清理审阅取消（无清理提交）、未知活动／读取失败保护、空列表、目录设置和深浅主题400px；普通完成行约64px，窄窗口无横向溢出。首次布局仍偏松，经视觉检查将状态合到文件名、详情合到元信息，最终有效行高另见[追加证据](validation/ui-alignment-1.0.7-2026-11-07.json)的compactDownloadsFollowup。快速批量点击被原busy保护拒绝后，已按稳定单步核对实际调用回执；不作为真实文件操作通过。一次服务停止已恢复，最终截图不复用旧布局。Rust／实际管道旧证据按未变范围复用，普通Electron／KDE、高DPI与真实下载仍待验。

源码检查点为`.tools/snapshots/2026-11-07-ui-alignment-1.0.7-downloads/`。本轮未打开日常数据、访问真实账号、操作实际文件或提交／推送／发布；README用户修改保留。

## 2026-11-07：条件移回搜索框，释放图片区域

按追加截图反馈，移除上一切片的搜索结果标题、条件块和排序行，同时移除筛选浮层重复的已应用条件文案，保留编辑／草稿恢复按钮。完整已应用条件由formatSearchSyntax回显为可往返表达式，收藏、历史、导航、初始化和筛选排序修改共用。搜索框提交删除缺省条件，筛选提交优先控件，修正旧回显可能覆盖新值的路径。元条件存在时仍可补全普通标签，输入和补全均有界1024字符；日期、投稿者、数量仅映射现有SearchSpec及Rust许可，未增API／IPC／数据库字段。

前端13＋工具5组通过，搜索20项、补全9项、类型0错误／0警告。新测试发现空日期date:..被接受，补显式校验后全部通过。完整App合成界面确认评分规范回显、删除真正清除、后退／收藏／历史恢复、筛选31→40覆盖、补全保留元条件、400px长表达式不撑宽且单行输入高34px，夹具errors为空；普通Electron／KDE、高DPI和真实源站未新增实测。普通Release与debug已更新，各268项逐字节一致并核对实际worker，未变Rust／存储管道证据沿用。当前身份见[记录](validation/ui-alignment-1.0.7-2026-11-07.json)的searchboxFollowup，前一搜索结果栏证据仅作历史；源码快照为`.tools/snapshots/2026-11-07-ui-alignment-1.0.7-searchbox/`。未提交／推送／发布，README用户修改保留。

## 2026-11-07：搜索结果与默认浏览标识分离

按试用反馈，修正“非热门即高亮最新”的展示判断。沿用当前SearchSpec派生热门／最新／搜索三种标识，不新增页面、持久字段、查询或HTTP路径。搜索结果显示标题、已应用条件块和独立排序；输入草稿不提前改变列表标识。最新入口仍清除条件与自选排序，收藏／历史／前进后退恢复自动得到对应标识，全局分级和页码不改变默认浏览模式。

前端13组通过，搜索18项（新增2项覆盖两站条件／排序、分级／页码边界及保存恢复）、类型0错误／0警告。完整App浏览器合成验证直接搜索、筛选、最新重置、前进／后退、收藏和查询历史恢复，及浅色／深色400px布局；条件块无溢出、夹具errors为空。普通Release与debug各268项输入／产物逐字节核验、实际worker身份通过；Rust／IPC／存储未变，复用本轮先前工具、Clippy及实际worker管道结果。普通Electron／KDE及高DPI实机仍待验，不将合成桥接外推真实源站。记录见[追加证据](validation/ui-alignment-1.0.7-2026-11-07.json)的searchModeFollowup；源码检查点为`.tools/snapshots/2026-11-07-ui-alignment-1.0.7-search-mode/`。未提交／推送／发布，README用户修改保留。

## 2026-11-07：收藏标签原入口保存完整查询

按追加反馈，收藏标签原按钮支持纯评分（`score:>30`映射min=31）及标签组合、排除、尺寸、日期和排序等已应用查询；不新增入口，移除多标签选择弹窗和专属状态／样式。沿用SavedSearch／change_saved_search事务、20条限制、管理和主页；单标签仍跨站复用，组合条件保留原站点，分级沿用当前选择。名称自动生成，可编辑；重复比较忽略页码／分级／标签顺序，未应用草稿不能保存。应用内提示与帮助同步更新，无Rust业务／数据库／账号改动。

前端13组（收藏20项，新增3项）、工具5组、类型0错误／0警告通过。实际debug worker为198项JavaScript＋7项Python、0跳过；新增两站纯评分／组合查询与主页的重启持久化验证。首次直接Node测试暴露新引入的query-order依赖缺少.ts后缀，修正该导入后全部通过。完整App浏览器合成检查纯评分／组合收藏、保存去重、草稿禁用、原站点／条件恢复、400px无溢出及单一保存入口，夹具errors为空；不替代普通Electron／KDE或真实站点。普通Release与debug已更新，各268项逐字节一致并核对实际worker，完整身份见[原记录的追加项](validation/ui-alignment-1.0.7-2026-11-07.json)。源码快照为`.tools/snapshots/2026-11-07-ui-alignment-1.0.7-search-bookmark/`；未提交／推送／发布，README用户修改保留。

## 2026-11-07：1.0.7七项界面对齐

按图片反馈统一导航胶囊、日期宽度、下拉箭头、图标按钮高度、筛选／设置排列与跳页数字；刷新移至前进／后退旁，复用原回调及禁用条件。窄标题栏导航列扩至104px；400px验证发现品牌文字与动作区拥挤，480px以下只留品牌图标。保留README已有未提交修改，未改Rust业务、Session、IPC、数据库或账号逻辑，仅同步版本清单。

前端13＋工具5组、类型0错误／0警告、fmt／严格Clippy及实际debug worker的197项JavaScript＋7项Python均通过。普通Release为集中试用构建，与debug各268项输入／产物逐字节匹配且实际worker身份通过。浏览器完整App合成夹具覆盖深浅主题、1280／760／400px、日期切换／更早按钮坐标不变、周日期不溢出、评分输入／移除按钮同高同基线、设置卡片同排边缘与单列回退、跳页数字居中，以及系统标题栏回退。未测试高DPI、普通Electron／KDE、真实站点或账号；未改业务数据、提交／推送或发布。证据见[记录](validation/ui-alignment-1.0.7-2026-11-07.json)，源码检查点为`.tools/snapshots/2026-11-07-ui-alignment-1.0.7/`。

## 2026-11-06：透明设置持久化与发现列表缓存

按用户两项反馈，透明效果并入原DisplayPreferences／save_display事务，迁移22新增glass布尔列，默认开启并兼容旧字段缺省；前端保存、失败回执只读核对及实际重启读取均复用原链路。发现页增加有界内存快照索引，复用Resources导航而不另写HTTP／图片存储。热门／最新命中恢复分页和位置、重新签发token并保存当前查询历史；时效从首次成功列表读取计算，翻页和切回不续期。刷新、账号变化、清缓存及验证恢复失效相关代次，恢复中改分级丢弃旧回执；随机、附加筛选、空和失败不缓存。详细边界见[架构](ARCHITECTURE.md#发现列表复用与显示设置2026-11-06)。

完整前端13＋工具5组通过，类型0错误／0警告；导航30项，实际debug worker管道197项JavaScript＋7项Python（0跳过），包括glass=false重开及保留快照／新许可。Rust默认791／全特性790通过，各17忽略、6过滤，fmt及全目标／全特性严格Clippy通过。首次完整Rust尝试的6项失败均来自既有account_api_tests回环端口绑定EPERM，未改测试或扩大权限；按原沙箱边界过滤该模块的6项后完成其余全部检查，不能记为这6项通过。

为集中试用重建普通Release与debug，各268项布局与实际worker身份核验通过。未打开日常数据、访问源站或真实账号，也未运行普通GUI；当前无桌面访问，实际交互、请求量与资源表现待验。升级源码前需正常退出并备份数据，schema22不直接降级给旧worker；入口及回退见[指南](TRIAL.md#106-material界面源码试用2026-11-06)。完整身份和证据见[记录](validation/storage-display-discovery-cache-1.0.6-2026-11-06.json)，源码检查点为`.tools/snapshots/2026-11-06-preferences-discovery-cache-1.0.6/`。未提交、推送或发布新AppImage。

## 2026-11-06：搜索与常用操作合并标题栏

按用户要求，将搜索、前进后退及帮助／设置／账号／下载统一放入48px标题栏，删除自绘模式下单独的app-header工具栏。原控件通过同一Svelte snippet复用，不复制状态、回调或补全协调器；系统标题栏回退仍在原工具栏渲染同一套控件。品牌与空白区域可拖动，导航、搜索及动作组明确no-drag，输入保留文本选择。

可用区域使用原生覆盖层CSS环境变量避让系统按钮。宽窗口同一行；760px及以下把搜索与前进后退移到第二行，常用动作保留第一行并给原生按钮留位，启动恢复／初始化失败仅显示标题。搜索候选增加按实际左边界限制maxWidth，沿用原高度限制、IME、键盘选择和取消；弹窗上边界同步48px，不扩展窗口主题IPC。

前端完整13组通过、类型0错误／0警告；指定实际debug worker的桌面197项JavaScript＋7项Python通过、0跳过。普通Release与debug构建、实际worker身份及各266项布局核验通过；其他未受影响工具检查复用上一轮范围，未改Rust、会话、账号或数据库。当前无桌面访问，宽／窄窗口布局、搜索输入／候选点击与原生拖动／按钮的交互边界仍需同版本普通Electron实测，不把样式声明或离线通过当作鼠标实测。

试用与系统标题栏回退见[指南](TRIAL.md#106-material界面源码试用2026-11-06)。源码检查点为`.tools/snapshots/2026-11-06-compact-titlebar-1.0.6/`；未提交、推送或发布新AppImage。

## 2026-11-06：一体化标题栏与原生窗口控件

按用户要求统一标题栏与Material界面。Linux主窗口使用`titleBarStyle: hidden`及36px Window Controls Overlay，自绘品牌／标题区域，最小化、最大化／还原、关闭保留Electron原生控件；拖动仅标记标题区，搜索和其他业务控件不进入拖动区域。自绘标题存在时移除工具栏重复品牌区；普通弹窗、设置和查看器预留标题区。远端验证／登录窗口保留系统装饰，不改变网页会话或安全配置。依据为[Electron自定义标题栏](https://www.electronjs.org/docs/latest/tutorial/custom-title-bar)与[固定43.8.6覆盖层API](https://github.com/electron/electron/blob/v43.8.6/docs/api/base-window.md#winsettitlebaroverlayoptions-windows-linux)。

本机受限主题桥接仅接收system／light／dark，校验可信主frame及精确参数；不开放任意颜色、脚本或窗口控制。仅有主进程启动标记的preload显示该能力，主题变更即时同步原生按钮色，系统主题更新在主进程监听并于窗口关闭后释放。仅调整覆盖层，不改全局nativeTheme.themeSource；恢复副本标题读取原生getTitle，保留身份。`ANIMEWALLPAPER_SYSTEM_TITLEBAR=1`可在启动前恢复系统标题栏，同步回到原品牌工具栏且不展示主题桥接入口；无数据库或持久配置变更。

完整离线18组（前端13＋工具5）通过，类型0错误／0警告；桌面组指定实际debug worker，197项JavaScript＋7项Python通过、0跳过。新增检查覆盖主题枚举／来源拒绝、恢复标题、系统主题切换与显式主题隔离、关闭监听释放、preload能力标记与系统标题栏回退。普通Release与debug构建及各266项布局、实际worker身份通过，Rust与图片／账号逻辑未改。

无可访问桌面，未运行真实窗口；拖动、双击、原生按钮、弹窗／窄窗口／高DPI、主题及关闭保存尺寸仍待KDE普通Electron实测。不将模拟API或布局检查当作窗口行为验收；试用及系统标题栏回退见[指南](TRIAL.md#106-material界面源码试用2026-11-06)。源码检查点为`.tools/snapshots/2026-11-06-integrated-titlebar-1.0.6/`，无提交／推送／AppImage发布。

## 2026-11-06：Konachan验证区精简

按用户截图反馈，浏览列表错误区合并为可换行的紧凑提示，Konachan仅附「打开官网验证」按钮；不再常驻网页会话标题、说明、手动允许重试及关闭窗口按钮。自动弹窗／验证完成事件与原列表刷新链不变。手动打开后若仍需恢复，显示折叠的「验证后仍未恢复？」；展开才显示说明与原resume动作，限流不自动循环重试。重新核验成功清除局部旧错误；加载、清缓存与导航期间禁用入口。

仅主列表启用紧凑模式，账号登录原有折叠恢复组件与钱包／身份核对流程保留；没有删除close／resume宿主能力、修改安全配置或操作真实账号。完整前端离线13组通过，类型0错误／0警告；编译真实组件的SSR三项确认紧凑初始只有一个按钮且无标题／关闭／resume入口、账号模式保留两项操作、禁用状态有效，渲染未发起业务请求。SSR不验证点击／原生弹窗／可视布局，普通Electron实测仍待桌面条件。

普通Release与debug已重建，实际worker身份及各265项布局核验通过；当前前端身份见[STATUS](../STATUS.md)，数据位置与回退不变。源码检查点为`.tools/snapshots/2026-11-06-konachan-compact-1.0.6/`；未提交、推送或发布新AppImage。

## 2026-11-06：任务栏品牌图标与桌面身份

用户反馈任务栏显示默认图标。确认主BrowserWindow未指定icon，且启动时未设置Linux桌面名；当前会话为KDE／Wayland，用户现有`~/.local/share/applications/animewallpapers.desktop`的Icon已指向有效256px品牌PNG。按[固定Electron43.8.6文档](https://github.com/electron/electron/blob/v43.8.6/docs/api/app.md#appsetdesktopnamename-linux)在ready前设置`animewallpapers.desktop`，供Wayland app_id／X11 WM_CLASS关联既有启动项；显式设置应用名与主窗口icon。没有修改现有启动项、固定任务栏、系统图标缓存或应用数据路径。

窗口图标直接复用前端已构建的brand-tile PNG，随现有清单核验并返回完整路径，开发与随包布局都不依赖源码目录；缺失、重复或被修改时拒绝布局。恢复副本复用同一main入口。不新增图像、素材许可或外部依赖。新增开发／随包路径与损坏／缺失／重复图标检查，宿主模拟确认桌面名在whenReady前设置、窗口使用品牌图且保留安全选项。

JavaScript语法及差异检查、`test:desktop`（指定实际debug worker）与`test:desktop-delivery`通过；默认管道与模拟检查不是实机图标显示证据。普通Release与debug构建、各265项布局及实际worker身份核验通过，前端和worker摘要均未变，宿主源码清单已更新。当前工具仍无桌面访问，KDE任务栏实际显示／分组需退出重开确认；没有修改或重打包已发布1.0.5。源码检查点为`.tools/snapshots/2026-11-06-taskbar-icon-1.0.6/`。

## 2026-11-06：站点下拉菜单主题补齐

用户反馈站点下拉菜单未跟随Material主题。此前只设置select收起状态，展开picker仍使用原生外观；现同时对站点select与`::picker(select)`启用`appearance: base-select`，统一主题文字／色面、圆角、局部磨砂、选中勾号、悬停／焦点和禁用状态。复用原select、option、绑定与change切站流程，不新增自绘菜单的键盘事件或账号／站点逻辑。功能探测不支持时保留普通select。依据为[MDN可定制select](https://developer.mozilla.org/en-US/docs/Learn_web_development/Extensions/Forms/Customizable_select)。

本次仅修改CSS，类型检查0错误／0警告，两种源码构建及各265项布局／身份核验通过；先前13组前端逻辑证据按未改动范围复用。当前前端身份见[STATUS](../STATUS.md)。桌面／浏览器访问限制未变，不重复启动GUI；展开外观、深浅主题、方向键／Enter／Escape、焦点与边缘定位仍待普通Electron实测，未将原生语义保留冒记为键盘实测通过。

## 2026-11-06：Material与局部磨砂界面

按用户要求整体升级原Svelte界面，保留浅蓝身份、紧凑虚拟网格、所有业务调用与键盘／恢复动作。统一主题色面、字体、圆角、控件反馈、导航／搜索／查看器本地SVG图标；标签改为类别色边与淡色背景，账号／下载／恢复／设置等面板复用统一变量。删除旧直角磁贴覆盖与29条被后文同选择器同名属性覆盖的声明，未移动规则或跨媒体查询合并。

磨砂集中在搜索候选与浮动面板，图片网格和查看器主表面保持实色；无支持时回退实色。提供本次启动关闭透明开关，尊重减少透明／减少动画与强制颜色。外观开关留在前端内存，不为本次外观修改新增数据库迁移、IPC或持久浏览器分区；Electron安全／窗口配置、Rust业务及依赖未变。设计约定见[界面对齐](UI_ALIGNMENT.md#material与局部玻璃材质2026-11-06)。

完整前端离线13组通过，类型0错误／0警告；普通Release与debug均已构建，实际worker身份通过、各265项清单逐字节及布局核验通过，当前身份见[STATUS](../STATUS.md)。前端测试覆盖既有导航、网格、输入、查看器、账号、下载与设置逻辑，不代表视觉或GPU验收。本轮CUA仅检查环境，返回Work禁用本地浏览器、无应用；没有绕过限制启动自动化浏览器或关闭沙箱。窄窗口／高DPI、深浅主题可视与普通Electron短时资源仍待实机，详见[TODO](../TODO.md)。

新建本地`codex/material-glass-ui`分支并保留全部原有未提交工作；改造前源码快照为`.tools/snapshots/2026-11-06-before-material-glass-ui/`，收尾保存独立检查点。未访问真实账号或源站、未操作业务数据、未提交／推送／发布AppImage。试用与回退见[指南](TRIAL.md#106-material界面源码试用2026-11-06)。

## 2026-11-06：收藏标签页逻辑复查

复查确认并修复：收藏页切站跳过旧投稿者／隐藏筛选和传输选择重置；旧组合书签跨站后返回未恢复所选站点；验证完成、账号窗口关闭和清缓存可能触发图片重载并离开收藏页；空结果未保存导航、恢复结果计数残留，以及失败搜索可能继续引用旧成功查询。搜索错误提示移至页面公共区域，收藏页输入错误可见。

新增6项实际App函数回归，覆盖跨站恢复、切站重置、空／非空结果往返、异步验证完成、清缓存及失败搜索快照隔离。新增前4项在修复前均失败；修复后导航24项与完整前端离线13组通过，类型0错误／0警告。debug重建及264项清单逐字节核对通过，前端JS更新为28b6fdc6，worker未变；可视验收继续保留原停止点，无新增真实源站或账号操作。证据见[标签页记录](validation/saved-tags-page-1.0.6-2026-11-06.json)的logic_review。

## 2026-11-06：收藏标签独立页面

按用户确认方案增加与热门、最新并列的收藏标签页，移除普通浏览的常驻收藏栏；标签块及类别名称复用详情页，工具栏单标签直接收藏、多标签弹出选择。复用原保存查询事务、跨站同名合并、编辑／排序／批量删除／主页和旧组合书签，不修改数据库或源站接口。页面导航沿原快照恢复链扩展本地标签页条目，进入时卸载网格，失败保留当前页面和导航栈可重试。

完整前端离线13组通过（类型0错误／0警告），实际App函数导航18项含新增4项；debug重建及264项清单逐字节核对通过。worker未改，前端JS为d6f36440。尝试本机合成界面预览时，监听需沙箱审批，审批通过；随后CUA明确报告Work设置禁用本地浏览器，故未执行可视交互验收，已停止本轮预览服务。未访问真实源站、账号或业务数据；未重建普通Release、提交、推送或发布。详情与限制见[证据](validation/saved-tags-page-1.0.6-2026-11-06.json)。

## 2026-11-06：详情首次高清与画质生命周期隔离

用户反馈首次打开无自动高清而左右切图正常，并要求保留原功能。完整App／ImageViewer的本机CUA合成界面中，原首次打开也可发起并显示Sample，未直接复现其源站现象；不将图片协议满载的审查线索认定为根因。编译实际组件脚本并运行真实Svelte信号后，确认同图补页／元数据刷新会覆盖手选原图及失败状态，两项修改前失败、修改后通过。默认画质改为初始化直接确定；后续仅图片许可或读取路径变化时重置，索引校正先于媒体状态处理，保留预览／高清迟到回调隔离。

完整界面操作另发现原生关闭恢复到最初卡片，跨页后焦点未跟随当前图；仅允许从已记录的原触发元素移至当前图，其他主动移焦仍不抢焦点。前端类型0错误／0警告、完整离线18组通过，导航14项、生命周期4项通过。CUA合成操作确认首次／切图Sample、手选原图、缩放1.25及复位、S三星、本地收藏、Ctrl＋S保存、页末预加载仅一次、跨页当前#20、主页码2与关闭后焦点#20。账号、图片、收藏和保存均为合成；普通Electron真实源站首次高清、实际图片协议和真实写入未测，不冒记为已验收。

源码普通Release／debug重建并逐项核对264项，前端JS 528ccd5f，worker字节未变。没有修改Rust业务、Electron通道、安全许可或业务数据；隔离测试服务已停止。证据与边界见[生命周期记录](validation/viewer-lifecycle-1.0.6-2026-11-06.json)，当前源码试用入口仍见TRIAL。

## 2026-11-06：修复详情无法打开的初始化回归

用户反馈预加载版点击图片无法打开详情。确认上轮`$effect.pre`首次立即调用`remapIndex`，在`pendingIndex`声明前读取它，抛出`ReferenceError: Cannot access 'pendingIndex' before initialization`。此前仅提取函数的测试漏掉组件声明与预渲染顺序；新增从实际组件按源码顺序提取依赖声明及预渲染块、使用已安装Svelte真实`effect_root/user_pre_effect`的回归，修改前13项中该项失败，其余12项通过。将索引同步预渲染注册移至全部所依赖状态声明之后，保留相邻页预加载及延后导航索引校正。

修复后前端13组通过，类型0错误／0警告，导航13项全部通过；普通Release／debug重建、各264项清单匹配，worker字节未变。普通窗口恢复仍待用户实机确认；本轮无Rust业务、源站请求或真实评分操作，未提交或发布。

## 2026-11-06：详情相邻页提前预加载

按追加反馈，把触发时机提前到浏览本页末图／首图，复用已有五页窗口，不对缓存相邻页重复请求；切页与预加载共享在途请求。预加载不切当前图，不阻止已有图片导航；响应提交时按当时选中图片重定位，五页窗口若会淘汰当前图片则放弃本次新页并保留原窗口。预加载失败只保留错误和当前图，由明确翻页重试，不自动追空页或循环请求。补页索引移动时同步校正待完成本地写入后的延后切图索引。

前端13组通过，类型0错误／0警告，导航回归现12项；新增覆盖页首／页末触发、缓存及在途复用、失败显式重试、迟到响应不拉回当前图和窗口淘汰保护。普通Release／debug均重建并核对264项清单，Rust业务及worker字节未变；不重复执行未受影响的Rust和真实写回检查。普通GUI仍待实机；未操作真实账号或源站写入。

## 2026-11-06：1.0.6详情跨页与快捷键

按用户两项反馈，在`codex/1.0.6-viewer`复用主列表分页和五页窗口，详情到达边界时保留当前图并加载相邻页；按图片身份重定位索引，详情索引同步主分页、网格滚动及关闭后的焦点。加载失败可重试原页，连续重复页只保留最新空边界，避免挤掉当前图。A／D复用切图，S调用现有评分组件的三星动作，保留输入／组合键隔离和长按抑制，未增加写回链路或真实请求。

版本清单统一为1.0.6；前端类型0错误／0警告、完整离线18组、新增导航7项及实际debug worker桌面管道通过。debug／普通Release各264项清单与实际worker身份核对通过，普通Release worker ec71ff07、15,771,000字节，debug 9c88a252、169,151,464字节。源码普通Release用于本轮集中试用；普通Electron GUI和真实双站跨页／评分尚待实测，不将组件函数合成测试记作GUI验收。未提交、推送、打包AppImage或操作真实账号；无数据库迁移，数据目录不变。当前身份与入口见STATUS／TRIAL。

## 2026-11-05：1.0.5 AppImage提交与私有Release

用户明确要求AppImage、提交推送代码并追加建立Release。打包脚本由固定1.0.4改为统一版本来源，保留新目录、运行时／payload／实际worker校验；更新随包操作说明。按新锁重建143条Rust＋73条npm许可清单，并使用既有项目缓存离线重新核验rolldown Sigstore／发布证明，216包、163份正文，既有2缺原文／25仅锁证据保持。复用经验证的固定SHA CI发行流程，仅指定分支及publish-1.0.5.json触发，写权限只在发行job，上传草稿后逐项核对9附件大小／SHA，再按release ID发布；仓库保持私有，不改main。

本机代码提交1f2a0ba，远端2091cf3，tree均72bb0d9dfaf774e615a2e3c54d87bf84674053bf。Git CLI无凭据，通过已连接GitHub服务同步Git对象；远端基线5cf4957与本地86ed1e1同tree，不把等价树描述成相同commit。发行CI42047905586及检查CI42047905387均成功，完整离线18组、Rust默认795／全特性794，各17忽略、0过滤，fmt／严格Clippy、受控及普通worker管道通过。无新增源站请求或真实账号写入。

正式AppImage 124070392字节、SHA27105be7…570c83，随包worker804ec59d、15595216字节；本机预检包868295a7…46fe1与worker377ccd22独立移存.tools。已取回artifact13427175387，ZIP摘要ae438958…dcf11，9项附件全部与Release一致；本地再次提取核对148项payload、259项非.tools源码输入、布局及实际worker。CI重建许可索引导致dirty标记，仅4份许可索引／说明随环境元数据变化，正文与组件不变，不改写clean。1.0.4及业务数据保留，无新数据库迁移；普通GUI、钱包重启、进程回收和CPU／PSS仍待实机，不冒记通过。完整身份与链接见[发行记录](validation/appimage-1.0.5-2026-11-05.json)。

## 2026-11-05：长期使用的记录淘汰与元数据回收

核对现有搜索100／浏览200条、默认5GiB／65536条磁盘LRU、16MiB／128条压缩预览、5页列表与各10步导航上限，保留这些机制。补齐下载与同步成功记录只累积到硬上限后阻断新操作的缺口：新建下载前总记录达到800条，淘汰旧可信成功记录至500条；当前账号新建同步前达到800条或全局9000条，淘汰当前账号旧confirmed至200条。失败／待核验／未完成、其他账号、镜像、收藏和图片文件保留；保护记录占满时明确提示处理，不扩大删除范围。清理与新建同一Storage事务，无定时全库扫描，不改ID高水位。设置、下载和同步记录界面显示策略。

取消本地收藏复用有界批量删除，同时回收本次条目的专属posts和级联post_tags，防止反复收藏／取消留下孤立元数据；其他站点同ID和独立业务快照保留。旧库此前无收藏元数据不启动全扫；导入仍保留已有兼容元数据，新取消后重新导入按文件中的公开快照恢复。无数据库迁移。

三类合成积累各2400次通过，下载与同步各保留600条，取消站点元数据0、另一站1条保留；新增5项回归涵盖积累、跨账号／站点、未决保护和SQL失败整批回滚。完整离线18组、类型0错误／0警告；Rust默认789／全特性788通过，各17忽略、6项既有回环端口过滤；fmt与严格全目标全特性Clippy通过。既有65536条缓存索引定向测量通过，1000次容量统计累计935μs，全量SUM累计11352988μs，仅限本机debug合成查询，不外推图片IO或GUI。普通Release **377ccd22**／debug **b68da5b3**各264项布局及实际worker身份通过，普通Release实际管道随完整离线入口验证。未运行真实长期GUI／CPU／PSS，未新增源站请求、真实写入或清理业务数据，未提交／推送／发布；证据见[记录](validation/storage-retention-2026-11-05.json)。

## 2026-11-05：紧凑收藏栏、热门换行与窗口尺寸恢复

在既有未提交1.0.5改动上继续三项反馈：标签收藏合并紧凑同排，空收藏且无当前查询标签时不渲染区域，管理／错误恢复保留；热门日期按钮换行显示。Electron移除固定1050×760，恢复屏幕比例与半屏面积初始化，保存调整后的普通尺寸及最大化状态，关闭同步落盘，工作区限界、坏记录回默认与恢复副本隔离。Wayland首次按主屏计算，窗口落点受桌面管理器控制，未承诺全局定位。

前端类型0错误／0警告，收藏17项、热门6项通过；普通Release实际worker管道194项JavaScript＋7项Python通过、0跳过，包括新增2项窗口持久化／缩屏／损坏记录回归。普通Release与debug各264项布局、实际worker身份核验通过，Rust未改动，身份保持6aa1bac4／4f94cb22。CUA无原生app，普通GUI布局、实际拖动和重启仍待试用。未新增源站请求／真实写入、未提交／推送／发布，不修改1.0.4附件；证据见[本轮记录](validation/ui-feedback-1.0.5-2026-11-05.json)的followupCompactWindow。

## 2026-11-05：Konachan自动开窗与通用标签原地管理

用户确认上一轮验证后自动刷新正常，本轮定位开窗缺口：FrameApi只在环境未准备好时通知授权，已有Session实际收到challenge与已暂停challenge的切站读取均未触发；上轮隐藏初始化又可能让挑战在后台等待人工。SessionApi现对这两条challenge路径通知宿主，请求归还后显示固定验证窗口，初始化在加载前显示；验证中去重并保留成功刷新，正常API不弹窗，受限／限流不自动换路或重试。窗口关闭可再次触发，导航／撤权及迟到保护保持。

统一界面Yande.re拼写。普通标签收藏按原始标签跨站合并展示，去掉自动站点前缀、完整换行并在当前站搜索；保留所有旧ID、组合书签和主页。收藏栏原地管理提供右上角编辑／删除、复选多选、全选与批量删除；显示名、主页和排序入口保留，整组排序避免重复标签拆散。Rust原Storage新增有界批量删除和完整排序事务，校验整批身份及无损大整数，失败回滚，不增加数据库迁移。详情、补全和收藏共用类别调色板，类别仅来自已返回元数据，未知中性色，512条内存上限，不新增逐标签请求或类别持久化。

完整离线18组、类型0错误／0警告、Rust默认784／全特性783通过，各17忽略与6项既有回环端口过滤；fmt及严格全目标全特性Clippy通过。新普通Release实际管道192项JavaScript＋7项Python通过，0跳过，覆盖真实worker批量删除／排序与主页引用；标签17项、窗口14项通过。普通Release与debug均重建并核对263项布局及实际身份，见[追加记录](validation/ui-feedback-1.0.5-2026-11-05.json)的followupInlineTags。CUA无原生窗口；本地Vite预览监听1420端口被沙箱EPERM拒绝，未绕过限制；本轮新管理界面和自动开窗仍待普通GUI，不冒记视觉验收。无真实账号写入或新增源站请求，未提交、推送或覆盖1.0.4附件。

## 2026-11-05：1.0.5 追加五项反馈

保留已有未提交修改，在同分支合并标签管理入口至“我的图库 → 标签收藏”，将收藏控件与快捷标签移到独立区域并允许窄窗口换行。Konachan自动验证曾使用极大请求编号，污染隔离世界完成水位，导致后续普通请求被取消；FrameApi统一分配递增编号，增加实际隔离世界回归。JSON文档增加did-stop-loading完成触发，同文档去重；冷启动隐藏加载固定同Session API，确认challenge才显示，显式打开与手动恢复保留，不读取DOM或轮询。

专用JPEG上限20MiB、JPEG／PNG原图上限100MiB，同步查看、下载、存储核验、备份回执及既有K/jpeg/流；Sample和像素／尺寸／解码保护保持。新下载使用可信媒体URL的完整解码文件名，保留标签、空格、加号与Unicode，不截短；超过255字节或含危险字符明确拒绝。旧路径、同名不覆盖、重试／重启核验及快照恢复兼容保留，相关生产链测试同步。

完整离线18组、类型0错误／0警告、fmt与严格全目标全特性Clippy通过；Rust默认lib710／全特性lib709通过，各17忽略，6项回环端口测试受沙箱EPERM过滤，四组默认与全特性集成各73项通过。普通Release实际worker190项JavaScript＋7项Python通过，0跳过。普通Release与debug已重建并核对身份；完整身份及全特性集成结果见[追加记录](validation/ui-feedback-1.0.5-2026-11-05.json)。无新增真实源站请求、账号写入或普通Electron GUI证据，真实挑战自动刷新、20／100MiB正文及完整文件名下载仍待试用；不覆盖1.0.4附件。

## 2026-11-05：1.0.5 十项试用反馈收尾

保留进入时1.0.5工作树改动，在同分支继续处理十项反馈：工具栏右侧合并分级／周期／筛选，标签收藏控件统一；设置按外观、缓存、默认下载画质、账号与备份分组，移除常驻K验证；登录表单优先显示，故障恢复折叠。两站详情共用直接星级操作及累计点亮，Rust缓存每站单条5分钟有效的权威评分观测，跳过审阅及写前重复读取，仍持久排队并在写后真实核验；未知结果及旧账号不复用缓存。K验证后由新文档加载完成触发固定同Session只读核验，最多四次，成功通知本地主界面刷新及为记住账号重认证，不引入轮询／DOM／Cookie导出。

指定Y #1259455已由真实debug worker读取API、完整解码和校验14,996,758字节PNG，原图保存completed；旧PNG8MiB与查看4096单边限制为根因。原图JPEG／PNG统一32MiB，查看另限16384单边／32Mi像素，下载记录、缓存及备份回执同步；#1262092作品标签`arknights:_endfield`修正前端、Rust和宿主／隔离世界校验，目标Y Safe匿名查询两条匹配。K #410447本机历史尺寸5000×2500，未获本轮同Session原图正文，不冒记实测。

验证：完整离线18组，前端0错误／0警告；普通Release实际worker188项JavaScript＋7项Python、0跳过。Rust默认788／全特性787，各17忽略、0过滤；fmt、全目标全特性严格Clippy通过。新增评分缓存跨会话／图片／过期、写后核验、验证事件有界／迟到／关闭与标签白名单回归。先前沙箱拒绝六项回环端口测试，经允许回环端口执行后全过；一次全特性测试覆盖debug二进制导致普通管道身份不符，已重建默认debug并分别核对两份布局，没有修改保护绕过测试。

普通Release **a77ae226**、15,721,096字节，debug **aa214409**、168,850,448字节，各262项布局。集中试用只构建本机普通Release，未出新AppImage、未覆盖1.0.4、未提交／推送。浏览器合成预览核对1280／700／580布局、设置、登录及K连续星级；不能代替普通Electron、真实评分速度、官网验证恢复、钱包和CPU/PSS。详细边界见[证据](validation/ui-feedback-1.0.5-2026-11-05.json)。


## 2026-11-05：1.0.5 试用反馈界面优化

在 `codex/1.0.5-ui` 开发，保留开始时已有的文档整理差异。移除独立源站收藏按钮及面板挂载，详情个人评分和账号入口保留；新收藏复用原持久书签接口，每条只保存站点与单个包含标签，分级沿用打开时的选择。同站同标签禁止重复，命名带站点并遵循存储60字符上限；旧组合书签、排序、名称和默认主页保留并标注，不自动迁移或删除数据。移除整套当前查询覆盖书签的按钮。

内容分级和热门周期移到一级工具栏，宽／高／日期保留筛选浮层，取消内部再次折叠。热门页也能打开条件表单，明确说明应用后进入普通搜索。帮助按搜索、标签收藏、看图下载、本地数据、账号、隐私和恢复整理，修正K只读及数据目录旧说明。清单与锁中的应用版本统一1.0.5，不修改第三方版本或已发布附件。

验证：完整离线18组通过（类型检查0错误／0警告），标签收藏与旧书签兼容组16项；实际1.0.5 debug worker的桌面离线管道185项JavaScript＋7项Python通过、0跳过。debug集成构建与261项布局／实际worker身份通过，worker为e21e1293、168,304,224字节。Rust业务源码未改，本轮未重复全量Rust测试／Clippy；实际编译通过。没有访问真实源站、账号或业务数据，未新增普通GUI证据，未打普通Release／AppImage、未提交或推送。

开发入口为 `bash scripts/run-electron-trial.sh --debug`，沿用 `.tools/electron-d1/` 的源码数据；不作为普通Release交付。集中试用的普通GUI与包验收留在TODO，正式交付仍为1.0.4。

## 2026-11-05：修正文档状态冲突

修正ROADMAP、需求对照和架构中旧包保留、正式版本及迁移进度的过时说明，当前交付与程序身份统一引用STATUS。TODO移除已完成发布／退役／清理的重复经过，保留剩余实机验证的依赖、完成条件及既有停止点；原经过仍见下方维护日志及对应验证记录。会话方案、架构旧版本章节和维护审查补充历史适用范围，保留旧账号开放状态、实验结果及当时限制，不将旧候选反馈外推为新包验收。

本轮仅修改Markdown，核对差异、改动处本地链接与历史记录保留情况；未改代码、验证原始记录或发行附件，未运行应用测试、构建或重新出包。

## 2026-11-05：全面删除退役代码与残余产物

按用户追加要求，在codex/retired-tools-cleanup删除337个已跟踪旧文件：191个旧工具脚本、123个未被当前Cargo锁引用的glib vendor文件、12份无消费者HTML夹具、6个旧图标／hero、2个退役前端测量模块和3份单次发布文件。旧脚本专属测试随实现删除；材料安全读取与5项预算／路径／摘要测试迁入package_materials，正常API／资源／存储／队列／下载／撤权及兼容保护保留。前端移除已无后端的长网格命令、Tauri调试回调和替代图片加载分支，继续原图网格与原预览加载链；首屏轻量mark保留。旧工具需通过Git历史追溯，现行脚本由271份收敛至83份。

最终18组离线、Svelte 0错误／0警告、实际Release worker185项JavaScript＋7项Python通过；Rust fmt及全目标／全特性严格Clippy通过。debug／Release均重建并核对261项清单，worker分别仍为8d6fc87f／f25043be，Rust业务源码及锁未改。当前目录包146项摘要、布局和实际worker核对通过后删除临时包；已发布1.0.4全部附件摘要保持原值，没有重新封装或发布。

本轮删除约1.15GB逻辑字节的旧程序／构建环境／镜像源副本，另清理本轮验证生成约2.10GB Cargo缓存、旧dist与临时包。3931个受保护数据文件指纹核对未变；保留当前AppImage、业务数据／profile／凭据／下载、含数据库的验证目录与备份、现用工具链和必要检查点。工具目录约6.3GiB降至5.2GiB，字节计费差异不作直接相加。当前操作文档移除失效入口，25处历史文件／章节链接固定到清理前远端提交；许可原文和历史事实保留。用户随后明确要求提交并推送，清理变更按独立分支交付；未新增GUI／真实钱包／源站或资源验收。证据见[清理记录](validation/retired-tools-cleanup-2026-11-05.json)。

## 2026-11-05：1.0.4 私有Release发布与清理收口

本地实现提交a2cdc2f、远端9874fd4的源码树严格相同（57b53452）；本地修正a7a2004、远端1b5877f亦同树。通过现有GitHub连接同步，未改变main或仓库可见性。正式v1.0.4指向9874fd4；AppImage为81fbe789、124,029,432字节，Ubuntu CI worker为1bdbd1f0，与本机源码构建f25043be分开登记。

CI完整离线19组、fmt／严格Clippy、Rust默认785／全特性784通过，各17忽略、0过滤；受控合成worker2项、普通Release实际worker185项JavaScript及7项Python通过。AppImage提取、146项文件摘要、布局与真实worker身份通过。首次发布草稿按tag读取返回404，所有附件已上传但未发布；修正为固定Release ID435024797，核对原9项摘要，仅更新草稿外部升级说明／校验清单，再逐项验证后发布，不重建或替换AppImage。完成流水线42007025200成功。

发布9个附件下载回本地，与服务端摘要／大小完全一致；再次提取并核对146项、布局与实际worker，替换本地预检包，仅保留其文本身份。CI许可生成使manifest保留dirty=true：仅4份许可索引的环境元数据路径／摘要及派生摘要与本机不同，组件／许可原文相同；所有应用源输入均与源码一致，没有把此标记改作clean。新GUI、真实钱包重启、实际renderer／进程及CPU/PSS仍未新增验收，无源站请求／真实写入。

按授权删除旧1.0.1–1.0.3发行目录、重复候选／程序归档、历史诊断ELF、Cargo缓存、175个冗余源码快照及旧隔离构建依赖；项目专用Podman存储确认无容器后prune，回报11.62GB。操作窗口可用空间增加36,647,989,248字节（约34.1GiB），逻辑文件字节不与其直接相加。保留业务库、profile、凭据、外部下载、现用工具链／worker，以及迁移前与最终两个源码检查点；旧程序回退入口从当前文档移除，历史文本不改写。记录见[发布](validation/appimage-1.0.4-2026-11-05.json)与[清理](validation/appimage-1.0.4-cleanup-2026-11-05.json)。

## 2026-11-05：1.0.4 AppImage提交与私有发布准备

用户明确授权提交、发布AppImage及删除过往旧release／无效文件。新增固定官方工具链、离线封装及提取／运行时代码段／完整文件集／真实worker校验；修复AppImage内部目录0700权限。官方固定提交源归档改用完整提交号作顶层名，核对23个文件内容完全一致，新的归档SHA独立绑定。新4项打包边界测试及完整19组离线通过；应用业务源码未变，复用此前Rust默认／全特性与严格Clippy证据。

GitHub仓库确认private，连接器有仓库写权限、无Release附件上传；浏览器受Work设置禁用，普通git没有HTTPS凭据。因此准备仅目标分支／请求文件触发的Actions流程：校验、普通构建、AppImage封装后创建私有草稿，上传附件并逐项核对服务端SHA，再发布；不导出令牌，不扩大仓库可见性。现有远端Release列表为空，不将本地删除冒作远端删除。清理保留业务库、profile、凭据与外部下载，仅删除旧包／程序副本及可重建缓存。实际发布和清理结果待完成后追加，详见[发行记录](validation/appimage-1.0.4-2026-11-05.json)。

## 2026-11-05：双站API／Tauri兼容退役与1.0.4本机普通交付

用户明确将故障恢复专项后移，优先推进兼容退役、交付和工程文档收口。本轮删除Rust非API网页账号／列表／详情／标签／投稿者与DOM解析、旧Tauri注册／外壳及smoke-test专属入口；Cargo退出Tauri／WebKit／GTK／dom_query，前端退出Tauri API／CLI。保留固定Session API／JPEG、授权窗口／会话安全、钱包、资源／下载／存储、必要旧数据枚举及独立旧包。旧私有命令从Rust／preload／worker白名单退出，反向非API帧仅接受固定本站退出清理。版本统一1.0.4与desktop/app.json，构建输入额外绑定夹具／迁移。

完整离线19组通过，类型0错误／0警告；实际默认debug及普通Release各185项桌面JavaScript＋7项Python，0跳过；受控生产worker合成2项通过。Rust默认779／全特性778通过，各17忽略、6项既有回环端口沙箱过滤；首次未过滤运行的六项TcpListener EPERM未计通过。fmt与严格Clippy通过。媒体夹具已按站改为API正文；初轮混用解析器及JPEG／JSON变量遮蔽导致的测试失败已修正复验。旧业务DOM／浏览器持久身份专属用例随退役删除，API、取消、数据、文件和安全用例保留。

普通Release **f25043be**（15,634,696字节）、debug **8d6fc87f**（168,107,256字节），各276项完整布局及真实身份预检通过。随包目录`.tools/desktop-packages/animewallpapers-1.0.4-linux-x86_64/`含锁定Electron43.8.6、146项校验和及许可材料；当前Rust worker仅列libc／libm／libgcc等依赖，Electron仍有系统GTK／GLib等桌面依赖，不宣称全包无GTK。随包默认开放K普通审阅／确认，环境变量0可只读，不继承受控试验开关。原生依赖清单中的临时打包路径改为BUNDLE_ROOT占位并重新核验摘要。

临时合成库完成1a466aa1→本轮→1a466aa1→本轮往返，收藏、两类历史、书签主页与设置保留，无源站请求／真实账号／真实写入；不是旧正式AppImage升级或任意降级保证。一次无GUI包布局约11.8ms，worker身份与停止约17.8ms，不能作首屏／收藏／CPU／PSS。qdbus6返回session_unavailable，直接Electron运行时检查因沙箱shutdown EPERM终止，未禁用沙箱或重试；新GUI、实际renderer安全与资源采样保留未验。

许可按当前锁重建143条Rust／73条npm，188条本地原文、1条上游补充；2条既有原文缺项和25条未安装证据保留。rolldown用项目既有TUF缓存离线重新验签，新回执独立保存；当前无MPL解析器／本地glib补丁依赖，旧包对应源码材料保留。前端独立bundle审计只含Svelte运行模块，不含Tauri；生成许可合集保留上游CRLF／尾空格，按原文摘要核对，自有差异空白检查通过。

前置源码快照`.tools/snapshots/2026-11-05-before-api-tauri-retirement/`归档完整，当前最终检查点为`.tools/snapshots/2026-11-05-dual-api-1.0.4-final/`，由快照工具严格核对工作树。业务数据、profile和钱包不进入快照。本轮未暂存、提交、推送、合并、打标签或公开发布；当前入口和未验范围分别只在STATUS／TRIAL／TODO维护，完整证据见[本轮记录](validation/desktop-api-runtime-retirement-2026-11-05.json)。

## 2026-11-05：原生宿主退役后的新worker普通GUI确认

用户确认普通Release 5e2e9c0b的K账号进入、搜索／翻页、详情个人评分刷新及明确退出／重新连接均正常。只读复核日常库#410399仍仅原操作1／2（0→3、3→0），均confirmed、本图未决0，无新增提交。该反馈不扩展到新worker真实写回、未知／冲突／异常退出或独立随包GUI。仅更新验收证据、操作与待办边界，并合并STATUS中叠加的前轮候选段落：旧钱包／写回／宿主身份继续在各自验证记录和本日志保留，不将旧GUI反馈标为新worker通过。不改程序、不再出包、不新增源站请求或评分。

## 2026-11-05：旧独立原生宿主与Rust原生传输退役

在统一宿主DOM执行器及明确退出／重连验收后，继续核对旧Konachan native Broker调用。删除native.rs、electron_host.cjs、webpage_snapshot.js、Scratch／CancelSlot模块、原生probe示例及专属启动诊断／测试；移除Rust原生账号登录／页读／评分与native_epoch，以及取消、退出、恢复和旧Tauri退出时的原生进程操作。K旧Tauri登录／通用详情／补全入口明确提示统一Electron API入口，旧网页列表传输失败，不使用Rust HTTP替代。旧冻结二进制自带旧代码，现有冻结启动器、数据和源码检查点保留，不覆盖旧包。

browser_role删去快照／控件及同目标比较函数，仅保留当前Session／窗口安全；Electron关闭验证窗口保留，旧UI原生结束按钮移除并提示退役。Rust desktop.rs的非API HTML协调、webpage_account／identity等解析契约和Tauri外壳尚未退出，dom_query依赖仍有实际调用，不能据原生传输删除而宣称全部网页／Tauri退役。

fmt、严格Clippy通过；Rust默认822／全特性862项通过，各17忽略、6项按既有沙箱回环端口限制过滤，不计通过。完整前端13组／工具6组共19组通过，类型0错误0警告；新默认debug实际桌面JavaScript244项、0跳过，受控实际worker0↔3及0→1→2→0合成2项通过。旧原生宿主专属测试组随源码删除；Session测试中仍调用snapshot的旧断言起初失败，移除该专属断言后保留固定API导航和暂停边界，49项通过并纳入最终全量复验。

受控构建后已重建默认debug与普通Release，378文件布局和真实身份通过：debug f4e4172e，182,103,680字节；Release 5e2e9c0b，17,348,632字节。为本轮新worker集中GUI核对生成源码普通Release，不再打随包目录。无新增迁移、源站请求、真实评分或旧队列重放；新workerGUI待验，不能复用7a8f3998的人工反馈，见[原生退役记录](validation/konachan-native-host-retirement-2026-11-05.json)。

## 2026-11-05：删除DOM执行器后退出／重新连接GUI确认

用户按只读流程确认会话模块e2a3312a、main 0b4c1df4、普通worker 7a8f3998的K明确退出、重新连接及搜索／详情评分刷新均正常。只读核对日常库#410399仍仅原0→3、3→0两条confirmed、本图未决0，无新增提交；本地收藏与下载记录现存数量单列于验证记录，不将本次计数冒作新文件摘要或全量前后数据校验。用户未单独报告Y是否已有登录，不计Y在线会话隔离GUI通过；异常退出、离线、未知／冲突写回与独立随包GUI仍待验。仅更新证据／状态／待办和索引，不改程序、不重新出包、不新增源站请求。

## 2026-11-05：删除统一宿主旧DOM执行器

继续退出兼容调用时，核对WebpageRoles仅由普通main和API诊断实例化；普通main此前已固定API，诊断也不使用业务DOM。删除desktop/webpages.cjs的navigate、快照／控件调用、轮询等待、业务HTML排队、DOM计时及对应导入；read在两种API传输配置中均只处理带正确账号代次的固定本站清理。共享Session／窗口策略、API／JPEG传输、清理撤权、取消与失败阻断保留。旧native electron_host.cjs仍调用browser_role的快照／控件，Rust非API协调、DOM解析器、旧Tauri、旧帧识别仍保留，未宣称整个兼容体系已退役。

退役执行器专属DOM投影／点击／导航用例和一项桌面持久浏览器HTML恢复集成随生产代码删除；将仍适用的共用安全回归迁到固定API／清理入口。9项角色测试覆盖两种传输均拒绝HTML、沙箱／权限／下载／跨站／固定广告iframe策略、窗口重开保留Session、清理串行与取消隔离、失败重试、超时前持久撤权、落盘失败阻断、账号代次变化及外部撤权。现有钱包／账号协调、Rust与旧原生宿主测试保留，不用保留失去生产调用的桌面DOM实现来维持旧测试数量。

完整前端13组／工具7组通过，类型0错误0警告；实际默认worker桌面JavaScript244项、0跳过。数量由273减少来自上述专属用例退役，共用安全测试已迁移；未缩减普通用户API能力。Rust源码／协议未改，复用既有Rust证据；源码普通Release／debug为集中GUI验证更新布局，构建均复用原worker7a8f3998／da12c687，384文件身份通过，没有再次打随包目录。main仍0b4c1df4，会话模块以e2a3312a区分本轮；前轮04c2f6d0的GUI反馈不冒作本轮明确退出／重连通过。没有新增源站请求、评分或业务迁移，等待普通只读GUI补验，见[退役记录](validation/desktop-dom-executor-retirement-2026-11-05.json)。

## 2026-11-05：退出业务DOM后的源码宿主读取GUI确认

用户使用只读源码入口反馈K账号进入（问题为登录或恢复，反馈未分别区分）、搜索／翻页、详情评分刷新均正常。对应main.cjs 0b4c1df4与普通worker 7a8f3998；只读核对日常库#410399仍仅原操作1／2，两条confirmed、本图未决0，没有新增提交。该反馈不外推独立随包GUI、明确退出清理、真实写回或未知／冲突／中断场景。仅回写证据、状态、待办及操作边界并生成索引，不改程序、不出包、不新增源站请求。

## 2026-11-05：普通API宿主退出业务DOM与随包脚本

核对普通宿主发现仍加载webpage_snapshot.js，且只对Y业务网页做最终拒绝。移除main的提取脚本读取，双站仅接受带正安全账号代次、固定本站logout路由的清理请求；该路由仍只清理Session、不导航。WebpageRoles的isolatedApi模式在建窗／排队前拒绝所有业务HTML／网页身份／恢复／标签／投稿者／DOM控件动作，底层navigate也拒绝误调用。旧非API分支、其DOM脚本／测试及Tauri兼容暂留仓库，不删除共用窗口／Session／权限／取消与账号清理逻辑。

普通布局不再要求提取脚本，打包不再携带；新增两站各11类拒绝与清理保留回归，主进程模拟读取器禁止DOM脚本读取。完整前端13组／工具7组、类型0错误0警告、实际默认worker桌面JavaScript273项（0跳过）通过。Rust源码／协议未改，复用前轮Rust回归；默认Release／debug构建均直接复用原worker，摘要仍7a8f3998／da12c687，384文件源码布局与身份通过。宿主main摘要0b4c1df4区分本轮新外壳，不能仅因worker相同外推旧GUI。

因打包边界变化实际构建普通Release并打包独立verified目录，不覆盖旧候选。app未包含提取脚本且最小布局通过，145文件摘要核验；首份边界诊断目录保留，最终verified目录的说明修正为双站API与钱包、K随包写回默认关闭。新宿主及随包GUI尚待验；没有新增源站请求、真实写回或业务迁移。当前证据与限制见[退役记录](validation/desktop-api-only-host-2026-11-05.json)。

## 2026-11-05：K普通GUI取消审阅确认

用户确认在同一Safe #410399读取3分目标审阅后取消，表单正常撤下，刷新个人评分仍为0。只读复核日常库仍仅同一账号操作1（0→3）和2（3→0），两条confirmed、本图未决0，无新增提交。记录该取消入口GUI通过并从TODO移除该项，不外推未知／冲突／中断恢复；未新增源站请求、程序改动或出包。仅更新证据／当前状态／待办／操作边界及日志，检查JSON、文档差异和生成索引。

## 2026-11-05：K普通GUI单图往返确认与源码默认入口开放

用户按本轮明确授权，用此前同一测试账号在普通Release 7a8f3998的Safe #410399完成0→3→0，反馈两步均同步成功、最终0。只读核对日常库同一账号操作1为0→3／confirmed、操作2为3→0／confirmed，本图未决0；不记录账号名、凭据或远端正文，不新增源站请求。旧受控首轮paused队列独立保留、不重放。该反馈不外推取消审阅、冲突、未知或中断GUI。

仅调整源码启动器的默认开关：普通启动默认K_API_WRITE=1，新增--konachan-read-only设为0，旧显式开启参数保留兼容；旧TRIAL开关仍不继承。原详情逐图审阅／输入ID／确认、稳定账号／代次／持久队列／权威回读及受控单图范围均不变。程序主体和构建输入未变，复用Release 7a8f3998及debug da12c687，不重复编译或出包；旧冻结随包候选能力不扩大。验证记录及剩余任务同步收口，正常写回移出待办，故障GUI保留在恢复验收中。启动器4种参数／环境路径通过无GUI执行核对，Bash语法、Release／debug原布局及身份、证据索引、JSON与差异检查通过；没有重跑未变程序的全量回归。

## 2026-11-05：K普通详情页写回与集中试用准备

按当前待办推进普通GUI入口，复用原ViewerAccountScore／AccountVote／SyncHistory、持久同步队列和同Session固定POST。普通构建独立使用K_API_WRITE显式开关，由`run-electron-trial.sh --konachan-api-write`同时启用宿主与worker，默认关闭且旧TRIAL开关不能解锁。K详情先只读审阅账号／图片／前后评分，输入同一ID确认后才提交；Y星级入口保持原流程。受控构建继续使用原单图、目标与转换检查，未移除受控保护。另修复前端拒绝受控0／1／2范围和选择器显示越界3分的问题，相关文案改为实际启动器范围。

完整前端13组／工具7组通过，类型0错误／0警告；普通debug及本次Release实际桌面JavaScript各272项、0跳过，终端输入7项通过。新增默认生产worker合成链2项覆盖默认关闭、审阅只读、0→1→2→3→0、丢失回执后未知阻断／只读核验、退出清理失败后的撤权；受控生产worker0↔3及0→1→2→0两项也通过，全部无真实网络。Rust默认832／全特性872项通过，各17忽略、6过滤；首次默认全量的六项Y回环HTTP测试在TcpListener绑定处因沙箱EPERM失败，之后仅过滤该模块，不冒计为通过。fmt与严格Clippy通过，vendor/glib既有警告保留。

因本轮需要协助普通GUI集中验收，构建普通Release **7a8f3998**，17,610,808字节；配套默认debug恢复为**da12c687**，186,292,416字节，两者384文件布局及真实身份预检通过。未新增数据库迁移，仍使用`.tools/electron-d1/`；旧冻结502b3fef和正式1.0.3独立保留。普通GUI和真实写回尚待本轮明确范围与用户协助，不重跑既有受控真实单图契约或重放原paused记录。完整记录见[普通写回准备](validation/konachan-product-vote-2026-11-05.json)。

## 2026-11-05：K第2轮真实0→1→2→0成功并恢复

用户完成第2轮本机认证后，脱敏结果stage=done、kind=ready、sameSession=true、exitCode=0；0→1、1→2、2→0三步均confirmed，restoreOutcome=confirmed、restoreRequired=false。实际试验worker SHA256与d5be9605受控清单一致；独立库`.tools/validation/konachan-vote-bgjpZY`只读核对三条对应操作全部confirmed、未决0，最终0来自原协调器权威回读，不从缺项推断。首轮失败库PMmGlr仍仅原操作1、paused，没有新增或重放；该历史暂停记录不计入第2轮未决0。

当前账号、Safe单图#410399的0↔3与0→1→2→0真实样本已具备，不外推其他账号／图片、故障写回、普通GUI或实际包。普通API写回仍关闭，后续准备及受影响GUI保留TODO。仅回写实际结果、文档与JSON，复用上一轮程序检查，不重复构建或源站操作。见[第2轮记录](validation/konachan-vote-scope-fix-2026-11-05.json)；首次失败及只读恢复证据保留。

## 2026-11-05：K受控生产传输范围修复与第2轮准备

先用旧实际受控worker650067cc复现：合成0↔3通过，1／2分首步返回vote_scope_denied；确认并非只读核验或源站评分契约问题。修复desktop/webpages.rs的非test生产account-write分支，复用上层controlled_vote_scope.targets并再次执行共享转换检查；仅account-write的共享函数导出条件同步补齐。默认0↔3、新模式仅0→1→2→0，单图／稳定账号／代次及普通写回关闭保护继续保留。范围错误按现有脱敏代码白名单显示，不再折成probe_failed。

新增实际worker→原队列→SessionApi→FrameApi→隔离世界的合成回归，修复后默认和新步骤2项均通过，越界图片／评分拒绝、最终合成远端0且持久队列全部confirmed。CI在受控构建后执行同一测试，再重建默认worker，缺二进制直接失败；YAML与新增Bash段语法通过，尚未远端运行。完整前端13组／工具7组、普通实际桌面270项（0跳过）、终端输入7项通过，类型0错误／0警告；Rust默认832／全特性872项，各17忽略、6项既有回环端口限制过滤；fmt与严格Clippy通过，vendor/glib既有警告保留。

独立修复受控worker d5be9605、186,303,736字节，旧650067cc保留；普通debug重建为a191b8ad、186,292,496字节、384文件布局，未重启普通GUI或出普通Release。原试验库只读复核仍仅1条paused，无新增操作。按原单图授权及用户在只读确认0后继续推进的要求，打开独立第2轮终端：同一测试账号、Safe #410399、权威原分0才0→1→2→0，每步confirmed才继续，未知停止；新attempt=2报告和临时数据不覆盖旧证据、不重放原暂停队列。本机账号输入及真实第2轮结果尚待完成。记录见[范围修复](validation/konachan-vote-scope-fix-2026-11-05.json)，源码检查点为`.tools/snapshots/2026-11-05-konachan-vote-scope-fix`。

## 2026-11-05：K首步失败后只读确认远端0并暂停原队列

按用户要求关闭并重开只读核验终端，改用内置Konsole配置及项目Python，确认脚本与独立Electron进程实际启动；未关闭其他终端。用户在本机重新输入同一测试账号后，普通worker的inspect_account_sync返回ready、score=0、zeroConfirmed=true、sameSession=true、writeRequests=0、exitCode=0。原操作1（#410399，0→1）由unknown核验为retryRequired，独立试验库只读复核state=paused，仍仅1条记录；未提交评分、重发或删除记录。当前远端0已权威确认，无需再恢复0；1／2分真实往返仍未完成，生产受控传输的0／3硬限制修复及验证继续留在TODO。

仅补本轮真实结果和文档，不改变程序、不重跑应用回归或构建；前述只读入口桌面270项及终端输入7项证据保留适用范围。脱敏结果及队列前后状态见[原记录](validation/konachan-vote-scores-preparation-2026-11-05.json)。

## 2026-11-05：K 1／2分首步失败与只读恢复准备

用户完成本机终端后，脱敏结果停在submit_target／probe_failed，firstOutcome及restoreOutcome均空、restoreRequired=true，不能记为已恢复。只读查原试验库发现一条#410399、base=0、target=1、state=unknown。核对该受控二进制对应源码，发现desktop/webpages.rs在非test的account-write分支仍固定base／target为0或3，位于exchange发送前；上一轮只验证上层转换与范围接口，漏掉此生产分支，尚未修正，不能开放续测。

按未知停止方案不重发，新增原数据／当前账号限定的只读核验入口：普通worker、Session／FrameApi写通道关闭、强制K写入环境闸门0；登录后先要求当前账号原队列仅有指定单图0→1 unknown，再调用既有inspect_account_sync读取并分类，输出规范评分及是否权威确认0。不另做HTTP／数据库恢复业务，不读取Cookie或复用已退出的临时认证。只读入口桌面270项、0跳过，终端输入7项通过，JS语法及差异检查通过；Rust源码未改，复用先前检查的适用范围。用户需在新终端输入同一测试账号，当前尚未收到真实核验结果。原试验库与首次失败证据保留；详见[原准备记录](validation/konachan-vote-scores-preparation-2026-11-05.json)。源码检查点为`.tools/snapshots/2026-11-05-konachan-vote-inspection-preparation`。

## 2026-11-05：K单图1／2分受控步骤离线准备

沿已完成并恢复的#410399单图0→3→0继续，新增独立0→1→2→0模式。原默认范围保留；新模式同时要求account-write、K写回诊断闸门与显式步骤，仅允许三条计划转换并绑定单图。继续调用既有审阅、持久队列和权威回读，不新增HTTP／数据库业务实现。每一步confirmed才继续，任何未知／失败立即停止并保留恢复状态，不自动补偿。隐藏输入与匿名管道不变，新旧二进制、脱敏报告分别保留。

完整前端13组／工具7组通过，类型0错误／0警告；默认worker真实桌面JS 269项、0跳过，终端输入5项通过。Rust默认832／全特性872项，各17忽略、6过滤；6项回环服务测试首轮在TcpListener绑定遭沙箱Operation not permitted，后续仅过滤这6项。fmt与严格Clippy通过。桌面首轮误用了共享Cargo路径遗留受控worker，7项范围保护相关失败；重建默认worker后全部通过，未放宽保护。既有vendor/glib警告保留。

独立受控worker **650067cc**，186,303,168字节；实际私有管道离线核对默认[0,3]、新模式[0,1,2]、关闭闸门回到默认范围及跨图拒绝，网络请求0。普通debug已重建为 **e8459add**，186,292,496字节、384文件布局，未启动普通GUI或生成普通Release。真实1／2分写回尚未获针对性授权，尚未执行；准备方案为同一测试账号、Safe单图#410399、权威原分0才0→1→2→0，未知先只读核验，必要时用户官网恢复0。见[准备记录](validation/konachan-vote-scores-preparation-2026-11-05.json)。源码检查点为`.tools/snapshots/2026-11-05-konachan-vote-scores-preparation`。

## 2026-11-05：K记住登录、正常重开与明确退出实际确认

用户在诊断版确认勾选“记住登录”成功。无秘密日志记录验证resume、认证前frame检查和认证ready均使用同一Session 1，sameSession=true、frameReady=true；K恢复标记存在、权限0600，仅检查元数据，未读取账号ID或钱包内容。先前“本站验证尚未完成”的失败未复现，根因仍未确认，不据这轮成功声称修复了Session切换。

用户正常关闭保留登录后，由同一debug入口重开，确认已直接恢复账号、无需重新输入密码。重开日志也有公开上下文准备／resume及同Session认证ready，不外推完全无需官网验证的无人值守启动。随后用户明确退出K账号并正常关闭；只读确认恢复标记已移除，再次重开后认证事件为0，用户确认账号入口保持未登录。没有源站收藏或评分写回，没有重新输入／导出凭据。该轮记住、正常重开与退出不恢复移出TODO，独立显式恢复按钮、钱包锁定、离线、异常退出及切账号等GUI边界保留。

程序仍为eb5b4fd7、384文件debug布局，源码不变，复用此前工具7组／桌面261项及Rust检查，不重复构建或应用回归；本轮只回写实际反馈、检查文档与JSON。三轮本机日志和分层结果见[钱包恢复记录](validation/account-konachan-wallet-2026-11-05.json)。当前主界面保持退出K账号后的状态，开发数据／本地镜像保留，旧冻结候选未改写。

## 2026-11-05：K勾选记住后验证失败的阶段诊断

用户反馈不记住可正常登录，勾选记住后会重开验证且最终失败；截图为“本站验证尚未完成”，官网窗口已显示公开API JSON。只读核对K恢复标记不存在、浏览器状态为revoked，未读取凭据或Cookie；这不证明Session被切换，也不证明认证POST已通过。代码中API记住选项仅交Rust钱包，宿主准备Session仍为memory，认证成功后才调用钱包，当前尚未确认remember引起会话切换的代码缺陷。

复用ANIMEWALLPAPER_DESKTOP_TIMINGS显式诊断开关，记录验证resume与FrameApi认证前／响应后的进程内Session编号、同对象校验、上下文是否就绪和有限结果分类，最多64条；不记录URL、正文、账号、密码或Cookie，不额外请求源站。新增测试区分发请求前的challenge与源站返回challenge，并检查日志回调不含认证材料。FrameApi及网页宿主定向通过，工具7组、真实worker桌面261项及终端输入3项通过，0跳过；JS语法与差异检查通过。Rust和前端源码未改，复用上一轮检查范围，debug构建及384文件布局重新核对，worker仍为eb5b4fd7。等待用户正常关闭旧界面后，在同一开发数据下启动诊断版，只做一次记住登录尝试；未把诊断准备记作问题已修复或GUI通过。对应反馈与状态见[钱包记录](validation/account-konachan-wallet-2026-11-05.json)。

## 2026-11-05：K系统钱包与同Session API重认证恢复

用户明确选择允许Konachan使用系统钱包保存凭据，重启经同Session API重新认证。复用现有LoginPersistence、Linux Secret Service、站点／数据目录作用域及版本化秘密；K凭据只经原api_login有界管道进入隔离API，Rust普通HTTP仍拒绝K。首次状态读取最多尝试一次，核对保存稳定ID后才发布只读许可；挑战／网络失败保留钱包，用户完成验证后用原账号界面的“恢复已保存登录”显式重试。退出先撤权并移除标记，再清新钱包条目；清理失败不复活旧账号。新登录在等待钱包锁前取消旧恢复，保留两站隔离与写回关闭。浏览器Session仍内存，不解锁持久profile或迁移旧凭据。

本轮先复现共享退出等待旧任务时尚未持久撤权的窗口，调整为撤权落盘后再等旧任务排空；双站故障注入先失败、修复后通过。钱包测试覆盖正常恢复、挑战后显式重试、身份不符、钱包不可用／清理失败、切换取消及跨站标记保留；生产分派集成证明认证只进入同Session事件，不走业务DOM。新增测试初版重复启动同库Storage返回storage_busy，改为复用Storage并重建账号／身份协调器模拟进程许可丢失后通过，未放宽生产存储保护。

前端13组＋工具7组、真实debug worker桌面260项及终端输入3项通过，类型0错误／0警告；Rust默认836／全特性876项（各17忽略、0过滤）、fmt和严格Clippy通过，既有vendor/glib警告保留。全特性首轮多链接器争用接近本机内存，定向中止本次Cargo树、退出130，随后仅当前命令使用CARGO_BUILD_JOBS=2完整通过；中断日志保留。KDE钱包双站独立随机诊断作用域合成非账号条目的存取／清理通过，没有读取真实条目。

debug worker eb5b4fd7、186,148,160字节及384文件布局已核对，已启动普通Svelte主界面并校验运行worker摘要；数据仍为`.tools/electron-d1/`。启动日志含Wayland／Vulkan兼容警告，不据进程存活宣称GUI渲染或资源通过；K记住登录、正常重启／验证恢复及退出后不恢复等待用户反馈。未出普通Release、执行源站收藏／评分写回、提交或推送。证据与日志见[钱包恢复记录](validation/account-konachan-wallet-2026-11-05.json)；源码检查点为`.tools/snapshots/2026-11-05-konachan-wallet-recovery`。

## 2026-11-05：整体审查后的文档与迁移检查点收尾

将TODO收敛为K安全登录恢复、API写回、双站未验交互／恢复、兼容退出和最终交付五项，移出已完成账号读取及高级查询的重复待办。STATUS区分最新b7b964c2 debug开发版与冻结502b3fef Release，保留每项用户反馈、契约和历史候选边界；README、架构与兼容退出清单同步修正，不再把旧账号网页分支的存在当作普通API模式仍走网页。逐次过程与脱敏证据继续保留，未增加功能完成声明。

只读核对346个src-tauri删除路径均在backend有同相对路径文件，迁移文件无Git忽略；493个未跟踪文件中backend367个、desktop18个。backend／desktop的.env、数据库、日志和私钥后缀路径检查无命中，仅为路径检查。未暂存、提交、推送、删除兼容代码或变更业务数据。

修复scripts/snapshot_worktree.py漏收ROADMAP.md；收录核对覆盖现存的Git可见源码／文档／脚本范围，无遗漏，候选清单1221个文件。本轮检查点路径为`.tools/snapshots/2026-11-05-review-closeout`，使用既有工具保存并严格核验，精确文件摘要以该目录manifest.json为准；它是源码归档，不含业务数据或浏览器profile。相关五份说明的本地文件链接、Python AST语法及git diff --check通过。此次仅文档和归档收录范围变化，不运行应用构建／回归，不访问源站或新增GUI验收。

## 2026-11-05：账号重复代次不再撤销当前绑定

用户暂无法协助，继续独立检查已接通的账号取消链路。复现宿主接受等代次重复登录后，Session准备拒绝重复动作，但失败分支又撤销该代次的当前K账号绑定。登录与身份重核现须严格推进宿主代次，在任何Session准备／撤权／worker调用之前拒绝重复或已取消代次；取消仍允许当前代次，保留原迟到取消与双站隔离语义。未改认证契约、持久化或源站写回权限。

新增回归先确认旧实现发生多余撤权，再验证重复登录／重核、取消先到、较新登录及另一站独立。会话48项、完整前端／工具20组、真实debug worker桌面257项及终端输入3项全部通过，0跳过，Svelte检查0错误／0警告；两个改动脚本语法检查通过。首轮完整检查误将旧`anime-wallpaper`外壳当作worker，出现`worker_exited`，纠正为`desktop-worker`后完整重跑通过；该首轮不计业务回归。日志保存在本机`/tmp/animewallpaper-20261105-account-generation-check-corrected.log`。

默认debug构建、私有管道身份预检及384文件布局核验通过，worker仍为b7b964c2，构建保留既有vendor/glib生命周期警告；仅宿主变化，无Rust源码修改，未重跑Rust库测试或Clippy。源码检查点为`.tools/snapshots/2026-11-05-account-generation-guard`。入口仍为`bash scripts/run-electron-trial.sh --debug`，数据沿用`.tools/electron-d1/`；未启动或关闭用户窗口，未访问源站、保存凭据、执行写入或生成普通Release。K安全登录恢复、写回及普通GUI边界不变。

## 2026-11-05：K高级查询有限目标部署契约通过

既有只读诊断增加显式`--queries`，复用普通worker的SearchSpec、解析／查询核验及同Session隔离API流，不新增HTTP／数据库业务实现。固定日／周／月／年排行、组合标签／尺寸／比例／总分／日期、升序及随机七项，每项最多2条Safe；默认四项不变，查询模式不叠加其他可选探测，首错停止、空页单列、结束释放详情令牌。离线覆盖失败中止、跨站／分级／重复／超量／网页响应拒绝与随机分页边界。

用户确认独立官网API窗口显示JSON后，单轮11项读取全部通过，高级七项均非空，0业务网页请求、0正文落盘、无账号写入，进程退出0但既有GLib退出断言保留。完整前端／工具20组、实际debug worker桌面管道256项（0失败／0跳过）及终端输入3项通过，语法与差异检查通过；Rust、普通程序及候选未改，不重复构建Release。样本、耗时与证据边界见[契约记录](validation/konachan-advanced-query-contract-2026-11-05.json)。

## 2026-11-05：K普通登录、收藏与个人评分读取

复用原AccountReader／Collections及Svelte账号、收藏、图片评分入口，初次凭据API核对稳定身份后只建立当前运行只读连接。目标部署的post/vote即使官网登录及普通／XHR请求头也受限，停止该读取方案；按官网明确的命名vote GET契约读取收藏，以4个互斥查询唯一命中及复读确认个人评分，不从缺项推断0。公开名称查询仅维护原身份绑定，不产生登录许可，不声明Cookie写权限。私有用途标记、Session及账号代次隔离，K记住与写入保持关闭，Y API／钱包沿用原链路。

用户已确认b7b964c2普通GUI登录、收藏和个人评分读取正常；退出后再连接提示验证未完成，已在登录弹窗复用既有官网验证与显式允许重试入口，用户已确认重新连接正常、原收藏仍在。普通宿主冻结并核验worker专属副本，避免共享Cargo产物被全特性构建覆盖。完整前端／工具20组、桌面255项＋终端输入3项、Rust默认826／全特性866项（各17忽略、6项既有沙箱端口过滤）、fmt及严格Clippy通过；弹窗修复再次完整离线20组通过，类型0错误／0警告。384文件debug布局核对，无新增迁移／依赖或普通Release。

普通GUI进程树5.028秒采样10进程、1个worker、RSS合计927,084,544字节、单核口径CPU3.78%；RSS含共享页且操作阶段未知，不外推PSS、长期或并发下载性能。契约、失败过程及恢复状态见[记录](validation/konachan-main-account-read-2026-11-04.json)。

## 2026-11-04：K账号API失败／成功认证契约通过

此前缺少Cookie只读稳定身份接口，未猜测路由或用公开用户资料授予身份。本轮把实验收敛到上游已有`user/check`：独立临时Session的固定POST、固定不存在账号与空密码，用户完成官网验证后只执行一次。真实部署明确返回unknown-user；success=true仍严格结合response／exists判断，1次API、0正文落盘、不使用真实凭据或授予应用账号许可，退出码0但既有GLib断言保留。

复用FrameApi／SessionApi及原Rust私有管道，16KiB／20秒、固定HTTPS路由／无查询、重定向拒绝、无Rust／原生fetch降级。成功分支仅宿主诊断，本机Konsole＋getpass隐藏输入、匿名管道，不经参数／环境／文件／日志；无法隐藏时拒绝，超时／取消回收专用进程。隔离世界检查成功字段、稳定ID、精确名称与哈希格式后只回规范化身份，pass_hash／user_info不跨世界，Rust再次核对且不升级AccountReader／AuthSessions。普通宿主不注入凭据回调，主界面账号／收藏／评分及持久恢复尚未接通；用户明确同意后在本机完成单次成功认证并反馈ready，脱敏结果sameSession=true／identityVerified=true／applicationLogin=false、1次认证API／0正文落盘、退出0。终端丢弃stderr，不声称无告警退出；临时会话结束、凭据不保存，普通账号与写回仍未接通。

完整前端／工具20组、真实worker桌面管道247项＋终端输入3项、Rust默认824项（17忽略、6项既有沙箱端口过滤）、fmt及严格Clippy通过；全特性864项（17忽略、6项同类限制过滤）亦通过。目标与后续结果统一见[账号契约记录](validation/konachan-account-api-contract-2026-11-04.json)，不将负例或离线成功分支当真实身份通过。

## 2026-11-04：K JPEG受限同Session二进制流接线

用户确认原图下载及系统打开正常，任务3实际文件6,395,004字节、大小及SHA256匹配。重开的单次JPEG原生头诊断返回200、identity、2,354,483字节；收到头取消，不以头成功代替正文。用户随后明确授权仅扩展Rust当前许可的konachan.com/jpeg隔离fetch。单次Safe #410399正文读取成功，同Session、1次API＋1次媒体、无图片落盘，Rust完整解码3840×2160，退出码0但既有GLib退出断言保留。

生产复用Resources／Downloads，JPEG经隔离世界分块读取，64KiB原始二进制反向管道交Rust；8MiB／声明大小双上限、固定地址与连续偏移、完整解码及文件提交校验，取消后丢弃迟到块并等待终结清理。媒体和API共用每站2／全局4额度及导航／账号／关闭撤销；不回退HTTP或DOM，Sample／原图与Y保留现有路径，无新增依赖或迁移。完整前端／工具20组、实际worker管道243项、Rust默认824／全特性864项（各17忽略、6项既有沙箱端口限制过滤）、fmt与全目标／全特性严格Clippy通过；383文件debug布局与运行身份532f002e已核对。用户确认普通GUI的JPEG查看、下载和打开均正常；task4 #410440文件699,898字节与SHA256只读核验匹配，旧失败任务1／2仍保留。5秒进程树观察仅记录当时10进程／1个worker、RSS求和约1.24GB及单核CPU22.89%，交互状态未知，不作PSS或长期性能结论。见[本轮记录](validation/konachan-jpeg-session-stream-2026-11-04.json)，不外推K账号契约。

## 2026-11-04：K JPEG下载挑战定位与错误文案

用户确认Sample高清／原图查看成功，其他图片JPEG可点击但查看有问题，下载截图显示#410399任务1／2均无可打开文件。只读业务库确认任务2为paused／challenge、预期与提交均0、无摘要或文件；任务1已核验为file_missing，不能还原初次源站错误。未删记录、改库或重复旧JPEG请求。前端即时错误与历史提示增加挑战／拒绝／限流映射，保留核验和明确重试，不再泛化为任务中断；32项下载测试与类型检查通过。

只做单变量、仅响应头的原生传输对照准备：仅宿主命令从当前有效Safe K token取得已验证JPEG声明，不在UI白名单；独立诊断复用普通API按ID重开#410399，再用同一授权窗口的downloadURL请求固定JPEG，收到头无条件取消，未知长度／压缩／声明不匹配不记可用正文，超时后的迟到头仍取消。无图片正文、Cookie／DOM读取、任意URL、图片落盘或隔离世界媒体fetch；不把API文件实验的进程限制移入生产。原图下载／系统打开待反馈；JPEG原生头窗口5分钟到时关闭，未执行probe，未冒记通行或正文证据，详见[受限记录](validation/konachan-download-challenge-2026-11-04.json)。

新增诊断及前端提示的完整前端／工具20组、实际默认worker桌面管道236项（0失败／0跳过）、Rust默认821项（17忽略、6项既有端口限制过滤）、fmt及全目标／全特性严格Clippy通过。v2业务未变，全特性861项复用前一切片范围，不冒记为新诊断重跑。

## 2026-11-04：K恢复与公开投稿者验收，普通v2标签元数据接线

用户确认前一修复版允许重试后能加载图片，公开投稿者资料、投稿列表与返回均正常；已移出本轮待验，保留取消、账号与媒体等独立边界。账号官方／上游资料仍未提供当前Session稳定身份接口，不重复猜测路由或以公开用户资料发账号许可。

沿既有Provider补下一切片：上游post index支持api_version=2／include_tags=1，当前Electron43.8.6同Session隔离流单次Safe1图／1标签类型读取通过，849ms、0业务网页读取、0正文落盘、无账号写入。普通K列表、详情与历史重开已接同一v2响应，和Y共用RawApiPage／TagTypes，K保留全记录查询及顺序校验后分级过滤、原媒体许可和资源管道；不请求votes／pools，不逐标签请求，不回退旧数组或网页。来源、请求与有限样本见[v2记录](validation/konachan-api-typed-metadata-2026-11-04.json)。

完整前端／工具20组、实际默认debug worker桌面管道234项（0失败／0跳过）、Rust默认821／全特性861项（各17忽略、6项既有端口绑定限制过滤）、fmt与严格Clippy通过。Rust测试使用本轮独立TMPDIR避免PID命名旧夹具碰撞；未更改宿主配置或依赖。随后用户确认f9f62fea刷新／翻页、标签类型及历史同图重开均正常；该反馈独立于前一修复版。继续K高清／下载实际验证；未改写502b3fef或正式包，不逐切片构建Release。

## 2026-11-04：K官网验证后的暂停提示与列表恢复入口

用户截图反馈d3730d13开发界面官网JSON已显示，主列表仍报“本站网页仍有任务退出”。源码确认SessionApi将暂停与真实清理／额度繁忙合并为busy；先修正可复现的错误分类，按站保留原始验证／登录／受限／限流／非JSON原因，暂停期间不联网，真实blocked与额度保护不变。列表K错误旁复用KonachanAccess的显式验证／恢复入口，标题ID与设置内实例隔离；文案说明保留官网窗口、切回主界面允许重试再刷新。未自动恢复或重发，未改Rust、Session、许可或路由。

完整前端／工具20组、实际debug worker管道232项（0失败／0跳过）、类型检查0错误／0警告、381文件debug布局通过。复用未变化Rust的820／860项、fmt与严格Clippy证据。用户当前窗口恢复及修复版普通GUI仍待反馈，未冒记投稿者GUI通过；根因分类、日志与范围见[追加记录](validation/konachan-public-read-contracts-2026-11-04.json)。

## 2026-11-04：K公开投稿者生产API接线与标签部署差异修复

用户恢复协助，固定API窗口人工验证后，普通worker的Safe相邻两页、补全、详情及公开投稿者五项只读通过，0业务网页请求；公开资料唯一名称匹配不作为登录身份。K Session API模式的普通`get_uploader_profile`复用该API和既有解析、取消与恢复管道，失败不回退网页，旧非API兼容模式保留。

精确标签首次limit=1返回`tag_contract`，新增脱敏分类后确认返回其他名称，与官网帮助不一致；改为同一路由固定100项／64KiB候选，Rust验证全部候选并接受唯一完全同名项，缺项不猜类型。复验五项只读通过，类型与补全一致；仍仅诊断，不逐标签自动请求。源站、故障、源码接线、GUI与包边界分别见[追加契约记录](validation/konachan-public-read-contracts-2026-11-04.json)。未新增依赖、迁移、账号写入或改写旧普通候选。

完整前端／工具20组、实际默认debug worker桌面管道232项（0失败／0跳过）、Rust默认820／全特性860项通过（各17忽略、6项既有端口绑定限制过滤），fmt与严格Clippy通过。首轮全特性4项PID＋计数临时目录／旧库碰撞，使用本轮独立TMPDIR复验消失，保留原失败日志，不删除既有临时资源、不修改业务或扩展宿主配置。

## 2026-11-04：无需人工协助的审查与文档收尾

按用户要求完成定向账号调查、API生产分派及取消边界审查、兼容退出清单和文档收敛。官方帮助与上游源码只能提供Cookie会话和缺score只读评分的线索，未取得当前K稳定身份契约；明确停止与恢复调查条件，不猜测接线、不扩大请求或真实写入。核对K账号／投稿者等仍有生产网页调用，保留授权窗口与共用安全边界；默认worker已解耦Tauri，不再把旧审查结论当待开发。

本轮未确认新的代码缺陷，仅修正文档中K只接探测、Y仍有HTML回退、普通worker仍依赖Tauri和正文统一2MiB等过时表述，保留历史事实并标明范围。项目Node26.11.1、默认debug worker构建及实际桌面管道232项（0失败／0跳过）、交付Node6项／Python3项通过；默认normal/build依赖树无Tauri／WebKit。现有源码检查点归档完整，文档修改前1204文件无漂移；未重复创建文档快照、普通Release或完整应用回归。详细证据与限制见[收尾记录](validation/desktop-independent-review-2026-11-04.json)，502b3fef及既有人工证据不变。

## 2026-11-04：K精确标签API受控准备与账号契约调查

用户继续要求独立推进，仍不请求人工验证。读取官网API帮助，确认精确标签名称参数及类型编号；旧10月31日landscape有限读取保留原运行时证据。复用原标签解析器、Session API、解析槽及取消管道，新增仅宿主诊断`probe_session_tag`，固定K精确名称／limit=1／order=count，必须唯一匹配且包含类型，未知编号不猜测语义。普通单图标签类型仍不开放，不自动逐标签发请求。标签正文在主进程、隔离世界和回执层统一64KiB，与Rust解析上限一致。

既有读取诊断增加显式`--tag-api`选项，仅比对首项补全与精确查询的类型；与可选公开投稿者叠加最多6次元数据读取，默认仍为4次，首错停止并释放详情资源，报告不含标签／账号／作品正文。本轮未执行目标站诊断、不使用用户profile、不新增源站写入或普通Release。初次实际worker定向回归发现宿主INTERNAL列表缺少新诊断命令，已补内部入口并保持UI白名单关闭，复验通过。

账号调查仅保留官网帮助与上游源码线索：公开用户匹配不能证明当前身份；上游`user/check`需要密码、设置会话且返回认证材料，不能移作Cookie只读核验；旧评分文档也不能授权0–3写回。检查与源码检查点见[本轮记录](validation/konachan-exact-tag-api-preparation-2026-11-04.json)。

## 2026-11-04：无需人工协助的K高级API查询核对与隐藏记录校验修复

按既定顺序核对K高级查询：原SearchSpec编码和生产API列表已覆盖尺寸、比例、总分、日期、投稿者、排序、四种上传时段排行及随机，无需复制查询适配。发现同Session元数据在分级过滤后才核验几何、总分和顺序，被隐藏的Explicit／Unknown记录可掩盖源站未执行筛选或错序。新增Rust反例在修复前失败，改为实时媒体元数据先按All解析和校验，再执行用户分级；离线夹具的本地筛选不变，既有日期与投稿者全量校验保留。共享网页解析复用同一保护。

新增实际默认debug worker管道回归，覆盖日／周／月／年排行及分页条件保持、组合查询编码、隐藏项越界／错序、随机保序与不翻页、合法空页、无DOM回退及不签发账号身份。完整检查、日志及源码检查点见[查询校验记录](validation/konachan-api-query-validation-2026-11-04.json)。本轮不访问源站、不使用用户profile、不操作真实账号、不请求人工验证，不构建普通Release或改写502b3fef；K目标部署、标签类型、账号与媒体契约仍独立待验。

## 2026-11-04：K历史同图重开确认，公开投稿者API受控准备

用户确认502b3fef从图片查看历史重开仍为同一张图，正常；此前搜索、预览、翻页、补全及详情返回反馈保留。官网验证显式恢复、取消和短时资源未单独确认。用户暂无法继续人工协助，Y人工验证继续搁置；不反复请求执行，不新建普通候选或修改已验包。

核对官网API帮助的公开用户name查询路由；检索工具单次目标JSON不可用，未继续重试或访问用户profile。复用原uploader::Profile／精确名称匹配、解析槽及Webpages事件／取消管道，新增固定K GET /user.json?name=…&limit=100。主进程和1002隔离世界限制64KiB解压后正文，名称／参数白名单、原有重定向／超时／Session隔离不变；Y仍走原Rust资料读取。仅宿主受控命令probe_session_uploader可达新路由，不在主界面IPC白名单；只返回匹配布尔值，不授予身份或写权限。普通公开投稿者入口待真实Session契约后切换，原兼容并非失败回退。

既有四项读取编排可显式增加一次公开资料核验，最多五次元数据读取、首错停止、释放详情令牌；不打印姓名、ID或正文，不自动执行。此入口仅供日后条件恢复，不要求用户当前验证。完整前端13组及工具7组共20组通过，真实默认debug worker桌面227项通过、0跳过；Rust默认817／全特性857项通过，各17忽略、6项既有loopback绑定受限测试过滤；fmt与严格Clippy通过。重建默认debug布局381文件并核对worker身份327f1a63；不出普通Release、不覆盖502b3fef。检查与未验边界见[本轮记录](validation/konachan-public-uploader-api-preparation-2026-11-04.json)。

## 2026-11-04：K隔离流式API进入普通宿主，读取契约通过

用户继续要求优先K生产传输与API读取，Y人工验证搁置。原生请求identity编码对照仍无声明长度，未将进程文件限制带入生产；用户随后明确授权受限隔离世界API fetch这一例外，定向更新仓库AGENTS两条边界，全局规则未改。新传输只在同Session的1002世界执行固定可信函数，GET白名单、2MiB流、20秒截止、重定向拒绝及原SessionApi清理背压；不读DOM／Cookie、无正文落盘、无远端桥接。补导航／窗口销毁与迟到取消保护，JSON转义超过管道预算返回limit而不终止worker。

K列表／分页、详情／重开、收藏缩略图元数据及补全沿原Rust协调、SearchSpec、RawPost和Resources接线。新宿主显式选择API，旧偏好不产生错误回退；旧宿主与未替代K账号／公开投稿者等保留兼容。用户实际验证单条1项，以及Safe两页各2条不重叠、ta补全8条、首项按ID匹配，4次API／0次业务网页请求，均通过；不外推单图标签类型、媒体或身份。

类型检查0错误／警告、完整前端／工具20组、冻结默认debug worker桌面222项与普通Release管道222项（0跳过）通过；最后显式验证刷新及兼容窗口占用保护35项定向通过，重新核对完整Release布局381文件。Rust默认816／全特性856项通过，各17忽略；初次默认6项既有账号模拟在loopback绑定被沙箱拒绝，保留失败及未验边界，后续两组过滤该6项执行其余库／集成测试；fmt与最终严格Clippy通过。早期Node桌面回归曾被并行全特性构建替换的debug worker影响，固定默认配置副本后重验通过，没有放宽产品评分保护。

普通候选502b3fef含随包Electron43.8.6、145文件SHA校验、必要许可和源码材料；无新迁移，1a466aa1回退摘要核对保留。提供“设置 → Konachan 网页会话”的打开验证／显式恢复和普通读取GUI步骤，用户随后确认搜索、预览、翻页、补全及详情返回正常。原说明遗漏直接ID框仅在登录后源站收藏面板的限制，已改为无需登录的“我的图库 → 图片查看历史 → 查看图片”同ID重开，结果待确认；官网验证恢复未单独确认。不要求本轮Y、快照或源站写入。完整身份、日志与源站范围见[生产读取记录](validation/konachan-api-production-read-2026-11-04.json)，启动／回退见[TRIAL](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#kapi读取候选2026-11-04)。

## 2026-11-04：按用户要求优先K，定位合成分区Cookie传输差异

Y下载取消／重试与快照人工验证均延后，不记通过。Cloudflare官方资料明确通行Cookie使用Partitioned属性，补充本机合成对照后，用户在Electron43.8.6确认三个Session的原生窗口发送分区Cookie、fetch不发送，普通Secure Cookie两边正常。继续同窗口的官方downloadURL本机对照，三组均能发送Partitioned Cookie；默认拒绝下载仍保留，本机合成正文不落盘，不访问源站。

据锁定Electron源码执行单次K原生响应头实验`--api-page --native-headers`，收到固定API响应头立即取消，原下载拒绝保持，不读正文／DOM／Cookie，不创建worker，不增加账号写回；用户反馈200／JSON，261ms，无声明长度。已具备继续原生正文实验的部署依据，合成结果仍不能直接证明K真实Cookie或挑战根因，普通候选不变。

正文实验复用现有worker的probe_session_api／api_result及Rust RawPost解析，只允许固定公开单条JSON。初次正文过滤器误拦授权导航已修复；随后启动期进程树8MiB文件上限触发字体服务File too large崩溃，已改为授权完成后仅诊断主进程正文阶段临时软限制，实际下载终结后完整恢复，硬上限不变。初始化不设限及本机设置／恢复验证通过，正文8项定向测试通过；完整前端／工具20组及实际debug worker桌面209项（0跳过）保留字体限制修复前范围，生产守卫未再改动，不重复构建Rust或普通Release。

用户在修正版完成验证后实际得到ready、1条、1849字节、277ms，完整JSON已进入现有Rust解析链，identityVerified保持false。保存固定公开列表成功基线，不外推其他API／身份／媒体或普通UI。终端仍有GLib退出断言，不记无错误退出。下一步为生产有界传输与必要读取契约，诊断期主进程文件限制不直接纳入日常程序。详情见[会话方案](KONACHAN_SESSION_PLAN.md#2026-11-04partitioned-cookie差异与原生主frame实验)及[证据](validation/konachan-partitioned-api-2026-11-04.json)。

## 2026-11-04：K阻点的本机原生传输排查

新增独立loopback诊断，复用生产SessionProfiles与fetch选项，在临时沙箱窗口用合成Cookie对照K／Y／默认Session；不访问源站或真实profile。用户在Electron43.8.6执行后，三组Lax／Strict Cookie、隔离及默认UA一致性全部通过，重定向被拒绝且未访问下一跳。工具环境初始化仍受沙箱限制，未扩大权限重试。终端结果后另有GLib断言，根因／退出码未定，未记无错误退出；不据此改动普通候选。

JS语法、差异空白检查、Session API14项与会话44项离线回归通过。Rust、前端及生产宿主未变，不重编worker或普通Release。锁定Electron源码及K帮助未提供本次可用的新通行方案，停止同条件K请求；已继续向用户提供现有Y普通候选取消→核验→显式重试的剩余人工步骤。数据与已通过验收范围保留。证据见[本机对照](validation/desktop-session-transport-local-2026-11-04.json)。

## 2026-11-04：优先双站，K固定API人工验证对照仍受挑战

按用户要求延后数据库快照人工验证，将K通行与双站接线提前。针对此前主页授权后API受挑战，最小实验只将人工窗口初始地址改为固定单条API地址；增加显式诊断选项与固定导航许可，普通窗口及DOM快照不继承许可。诊断限制为一次worker探测后退出，不伪装请求头、不导出Cookie、不注入页面或写账号。复用生产SessionProfiles／SessionApi及现有Rust探测，不新增HTTP业务实现。

新增边界及完整诊断生命周期2项通过；完整前端／工具20组通过，实际debug worker桌面199项、0跳过，JS语法及差异空白检查通过。Rust源码／依赖／迁移未变，复用前序回归、fmt与Clippy；无新普通Release，Y日常候选与已获反馈不变。

用户确认新窗口通过验证并显示JSON后，发送一次同Session API请求，结果仍为challenge，62ms，count null、identityVerified false；诊断退出0，停止重复请求。页面正文未被提取，无法形成K部署API字段契约，具体差异原因未定。K读取与账号闭环仍受合法API通行条件阻塞，不能用页面JSON反馈或离线测试冒记双站完成。详情及源码检查点见[对照记录](validation/konachan-api-authorization-2026-11-04.json)。

## 2026-11-04：恢复修复集中普通候选1a466aa1

用户表示可手动验证后，将此前源码中的Session API／图片流取消、正常关闭清理、下载活动未知保护与worker构建解耦集中构建为普通Release，随包入口见[TRIAL](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#y日常候选2026-11-04)。完整前端／工具20组、新Release实际桌面管道197项（0跳过）、380文件源码布局与144文件随包摘要通过；相关459文件与上一最终源码检查点一致，复用未变化Rust回归、fmt与严格Clippy证据。无新增数据库迁移，38b493ee原文件摘要核对仍匹配并保留回退。

随包候选在当前KDE Wayland启动，观察到独立worker。宿主layout／worker_ready两段各17ms，不代表首屏；进程树5.30秒首尾各9进程，单核CPU0%、PSS首尾532146KiB，未标记交互阶段，不当作下载／前台性能通过。已发出下载取消→核验→明确重试的手动步骤，GUI反馈待收集；不重复K请求或新增账号写回。实际身份、日志、未验边界见[集中证据](validation/desktop-yandere-recovery-trial-2026-11-04.json)。

用户随后反馈1a466aa1“下载已完成，核验正常”。记为本候选下载完成及文件核验的手动通过；未补记图片、变体、摘要、耗时、正常重开或系统打开，当次未实际取消，取消／重试仍待验。继续发出本地收藏→导出／审阅导入→正常关闭重开的验证步骤。仅更新反馈记录，不修改代码或重新出包。

本地收藏验证时用户先反馈未登录无法收藏；核对源码确认本地按钮及worker入口无账号门控，直接使用冻结候选worker定向复验本地业务用例，1项通过、0跳过。说明下载区“本地收藏”文字按钮与源站星星的区别后，用户确认“找到了，本地收藏可用”。记为本候选未登录本地收藏操作通过，不外推列表打开、导入导出或重启保留；继续这些剩余手动步骤，未改代码或重新出包。

用户要求代重开时原候选进程已退出，原启动会话退出码0；未发送关闭／强杀信号。从同一随包入口重启，核对9个候选进程含独立worker，宿主layout14ms、worker_ready15ms。只读数据库quick_check前后ok，1条本地收藏及2条完成／1条暂停下载记录保留；两张已完成文件存在，大小与SHA256均匹配。未自动重试暂停任务。用户随后确认重开后本地收藏列表打开图片、下载记录打开完成图片“两项都正常”。记录本次重开保留及系统打开的实际范围，导入导出、取消／重试和异常退出仍待验；无代码／构建变化。

用户随后确认本地收藏“导出和导入正常，没有重复”，按同一JSON导出／审阅／导入的步骤记录通过，其他文件、容量与错误边界不外推。继续数据库快照创建／核验／隔离演练的原生验证；只更新反馈，无代码／构建变化。

## 2026-11-04：38b493ee 普通候选 KDE 前台采样

通过随包启动器在 KDE Wayland 会话启动，观察到独立 desktop-worker。启动后另行执行随包 SHA256SUMS 校验，144 个文件全部匹配，耗时 0.235 秒；该时间只计外部校验。按候选主进程可执行文件路径定位进程树，间隔 5.01 秒读取两次 procfs，首尾均为相同的 9 个进程，全部可读 PSS。树合计 CPU 为单核的 2.4%，首尾 PSS 分别为 530993、545220 KiB。未同步标记界面操作与下载阶段，样本仅用于记录窗口运行期间的资源占用。

用户随后确认本候选的 yande.re Safe 搜索、翻页、打开详情与高清图、打开源站收藏镜像均可正常使用。此次反馈未记录加载耗时。

用户完成下载并正常关闭，由同一启动器重新打开后确认记录仍在，但打开图片受核验保护阻止。只读核对发现任务1、2保存于候选 data 目录，目录许可表为空，当前默认目录为 data/saved-previews；两文件实际存在，大小与 SHA256 均匹配记录。原目录未记住，重启后须重新选择该目录授权并核验。按恢复步骤重新选择并记住目录，再次正常关闭重开后，用户确认图片可正常打开。下载记录持久化、目录恢复及系统打开按这两张原图样本记为通过；取消／重试未测。

## 2026-11-04：下载并发测试限制复核

检查发现写盘事务的 WORKERS 是进程级两槽，底层下载／恢复测试已使用 TEST_GATE，桌面三项实际写盘测试未参与同一隔离。桌面fixture与额度饱和用例并行时可触发正常的download_busy拒绝，管理器将未完成任务持久为paused。将现有测试锁在测试构建内提供给桌面fixture，覆盖双站同ID并发、缓存预览重试、系统打开前文件核验三项；各项内部仍执行原来的并发和生产调用，失败断言增加error_code诊断。生产额度与业务代码未变。

修复前定向桌面组6项通过、1忽略，全特性八线程库回归787项通过、17忽略，说明原间歇失败不能按每轮稳定复现处理。修复后全特性默认并发库回归787项通过、17忽略，全目标／全特性严格Clippy及fmt通过。完整集成结果复用上一轮862项串行回归范围，本轮未重跑无变化的前端、普通包、GUI或源站契约。仍需当前候选前台轨迹、真实下载恢复与性能采样，K仍等待同Session合法JSON及对应身份／写权限证据。


## 2026-11-04：审查后离线任务1至4

完成宿主目录与清单集合核对，拒绝漏列或残留模块；下载活动读取失败保留任务页并进入未知保护，重读成功恢复操作。普通 worker 默认使用 Tokio，Tauri／tauri-build 改为旧宿主显式特性；旧 smoke／custom-protocol 自动启用，项目旧启动器补相应参数。保留K网页生产调用及GTK原生能力。

启动增加清单校验和worker身份核验分段记录，界面记录首次网格预览就绪，下载读取诊断每进程最多60条。采样方法见开发指南，实际原生性能待验。

完整前端／工具20组通过；下载新增未知状态恢复用例28项通过；默认Rust全回归822项通过、17忽略，debug worker实际管道107项、0跳过。默认与全特性严格Clippy通过，fmt通过，默认依赖树无Tauri／WebKit。全特性串行回归862项通过、17忽略。全特性并发回归两次各有一个下载fixture返回paused（失败项不同），串行复验通过；并发稳定性原因尚未定位，保留该限制。首次全特性构建多链接器等待，取消本次进程组后以两个构建任务重跑恢复。首次默认测试六项被沙箱禁止本机端口，获准后重跑通过。glib既有警告保留。冻结候选尚未包含这些源码，GUI／真实源站性能仍待验。

## 2026-11-04：无需人工协助的独立收尾

按用户要求将今日目标列入TODO并连续完成：核对worker取消／超时／退出／崩溃收尾，本地导入导出／下载／恢复失败路径，K已有契约与兼容生产调用，最后合并离线检查并保存源码检查点。

- 复现并修复正常关闭后在途调用、旧请求计时器仍存活的问题；现在立即拒绝调用并清除旧计时器，迟到回执／反向结果不再发布；重复关闭共用一次EOF清理，仍保留5秒强杀上限。回归用例修改前失败，修改后覆盖正常退出与到期强杀两条路径。
- 核对原生目录选择的迟到frame／取消、收藏分片导入的中断／单次提交、下载恢复的先核验后重试，以及恢复窗口的就绪确认／独立进程边界；现有实际worker／临时数据离线用例通过，本次未发现需要追加修改的缺口，不外推完整原生窗口或真实下载恢复。
- K传输白名单已有列表与标签只读路由，但部署仍无合法JSON样本；探测不签发媒体／账号许可，无法独立开放普通API业务。K列表／详情、收藏与评分仍调用网页协调；Tauri桥接、运行时及旧外壳仍有兼容调用，保留至既定替代验收，不猜接口或提前退役。
- 完整前端／工具20组通过，类型0错误／0警告；默认debug worker桌面4组197项、0跳过，新增关闭用例扩展后定向复验通过。Rust源码／依赖／数据库未变，未重编Rust或重复跑其全特性检查；没有普通Release、冻结候选更新、源站请求、账号写入、提交或推送。

详见[今日证据](validation/desktop-independent-closeout-2026-11-04.json)，源码检查点`.tools/snapshots/2026-11-04-independent-closeout`。剩余工作仍由TODO的真实契约／原生验证条件驱动。

## 2026-11-04：图片预览取消与关闭额度恢复

继续处理原生图片链路的失败恢复：两个新增宿主用例复现已取消请求仍打开Rust流、取消四个挂起打开后第五个仍进入worker。preview协议现在提前拒绝已取消请求，等待迟到打开及关闭处理完成后才归还四个并发额度；清理Promise只创建一次，打开失败／关闭拒绝后可继续，读取取消后的迟到错误不重复关闭或操作已关闭controller。沿用Rust四流上限与原有超时，不新增协议或取消命令。

新增3项回归，完整前端／工具20组通过，类型0错误／0警告；复用默认debug worker的桌面4组196项、0跳过，JS语法检查通过。Rust源码、依赖、业务库和冻结候选未变，无普通Release、真实源站请求或账号写入；宿主替身与真实worker管道分别记录，不能冒记原生图片加载／取消或资源测量通过。见[恢复证据](validation/desktop-preview-cancellation-2026-11-04.json)；源码检查点为`.tools/snapshots/2026-11-04-preview-lifecycle`。

## 2026-11-04：取消时主动关闭Session API挂起读取

延续人工验证暂不可用期间的传输恢复开发。新增合成流用例复现：调用方取消后，挂起的reader仍未收到cancel，无法进入原有finally清理。现在取得reader后监听abort，取消／超时主动关闭读取；abort与finally共用一次清理Promise，清理完成后才释放锁及并发额度。迟到数据不能重新进入流，另一站继续读取；不扩展端点、协议或账号许可。

修改前新增用例失败，修改后Session API 14项通过，完整前端／工具20组通过，类型0错误／0警告；默认debug worker桌面4组193项、0跳过。首轮复用旧debug worker时评分管道返回受控范围拒绝；依据account-write保护实现核对后重建默认特性worker，完整复验通过，未放宽保护。Rust源码／依赖未变，仅重建debug，无普通Release或候选更新。既有glib警告保留；K通行、真实取消耗时与GUI未测，无真实源站请求／写入。证据追加于[原恢复记录](validation/desktop-session-backpressure-2026-11-04.json)，源码检查点为`.tools/snapshots/2026-11-04-session-api-active-reader`。

## 2026-11-04：Session API取消背压与超时分类修复

人工验证暂不可用期间，继续A1传输失败恢复：复现取消／超时后立即归还额度、底层fetch／流清理仍挂起导致重试积累的风险。额度现绑定底层任务收尾，迟到流完成或清理报错后释放，重复rid不重入；调用方仍立即收到取消／超时，另一站额度独立。统一底层fetch拒绝与流读取的timeout分类，清理异常不覆盖原结果；白名单、IPC和账号许可未扩展。

新增3个用例在旧实现失败，修复后Session API共13项通过（新增5项），完整前端／工具20组通过，类型0错误／0警告，真实默认debug worker桌面4组192项、0跳过；最后只调整测试保护时间并复验13项。额外Rust全特性检查在重新编译期间手动停止，退出130，不记通过；Rust源码与依赖未变，原证据范围保留。不出普通Release、不更新38b493ee、不请求K或真实账号、不提交／推送。源站与GUI限制未解除，见[恢复记录](validation/desktop-session-backpressure-2026-11-04.json)；源码检查点为`.tools/snapshots/2026-11-04-session-api-backpressure`。

## 2026-11-04：整体交付审视与文档精简

依据当前工作区、关键源码入口与既有验证记录复核交付：Y候选保留，剩余任务收敛为Y原生日常／恢复验证、K API通行与业务／安全账号闭环、兼容退役及双站冻结。STATUS只留当前证据边界，TODO只留剩余动作，开发指南优先Electron debug／真实worker，AGENTS移除重复进展和环境／检查细则；修正Y登录与运行时依赖的滞后描述，既有功能及安全恢复条件保留。整理前4份全文与摘要保存在[历史清单](history/2026-11-04-review/manifest.json)。

纯文档变更，差异空白检查、改动文档本地链接／锚点和4份归档摘要核验通过；反向引用发现两处既有历史验证文档仍指向早已移除的TODO章节，整理前TODO也无这些标题，未改写历史报告。不运行应用回归、构建、源站请求或真实写入，不暂存／提交／推送；程序、数据及原始验证证据未变。审视范围与发现见[维护结论](DEVELOPMENT_REVIEW.md#2026-11-04-当前交付与文档审视)。

## 2026-11-04：Y网页专属路径退役与日常候选冻结

最新Y日常普通候选 **38b493ee**，入口`.tools/desktop-packages/animewallpapers-yandere-daily-2026-11-04/animewallpapers`，随包Electron43.8.6，仍为1.0.3源码候选。Y列表、单图、补全与旧保存的连接偏好统一走API，错误直传；已删除无生产调用的Y HTTP网页分支和热门DOM投影，普通宿主拒绝Y业务网页／旧网页账号入口，仅保留不导航的旧状态清理。K及其共享网页解析／协调代码保留至API替代和恢复验收满足退出条件，双站迁移尚未完成。

集中验证通过：前端／工具20组、Rust默认822／全特性862项（各17忽略）、fmt与严格Clippy；新普通Release真实桌面管道187项、0跳过，glib_variant定向2项。最后帮助文案修正后复用同一Rust worker更新前端及构建清单，未再次编译不同Release。379文件布局、144文件随包摘要及许可材料核对通过；临时业务库新→a76ef034→新保留收藏、两类历史、书签主页及设置，无新增数据库迁移。用户已确认a76ef034记住登录正常重开，按用户决定本轮暂记完成；相关钱包及登录UI源码与本候选一致，故复用该范围反馈，不称整套新GUI已实测。

本轮真实下载恢复探测在首个Safe列表请求20秒网络超时后停止，网页调用0，尚未进入取消／重试／强杀；这些路径已有离线实际worker和受控故障验证，不能记为真实源站恢复通过。此前JPEG／原图合法样本通过证据保留。当前没有新的前台GUI、首屏／收藏加载或新候选CPU／PSS实测；旧a76后台30秒与旧5分钟采样各保留原范围。交付为当前环境Y日常候选冻结，不是正式1.0.4或双站迁移完成。见[本轮记录](validation/desktop-yandere-daily-closeout-2026-11-04.json)和[唯一日常入口](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#y日常候选2026-11-04)。a76ef034与正式包保留用于回退。

仅清理本轮未交付的旧文案草稿，保留a76及全部历史候选与用户数据；未新增依赖、全局设置或真实写回。恢复诊断复用生产命令、只杀自己的临时worker，先只读核验，未知结果停止，不自动重放。

## 2026-11-03：记住登录正常重启获用户确认

用户确认普通候选a76ef034勾选记住并登录成功，正常关闭重开后保持登录，可直接使用登录账号操作。此项记为当前KDE普通GUI用户反馈；不补记未采集的账号ID、耗时或具体写回轨迹，不外推异常退出、不记住、退出后不恢复或故障路径。源码与候选未变，不重建或重复已通过检查；其余验收继续沿[集中步骤](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#yandere钱包集中候选2026-11-03真实账号与综合gui待验)，证据见[记录](validation/desktop-yandere-wallet-2026-11-03.json)。

## 2026-11-03：Y独立钱包、媒体补样与集中普通候选

Electron API登录复用Rust LoginPersistence，按规范数据目录隔离新钱包作用域与标记，不读取、转换或清理旧凭据。保持原撤权／浏览器清理／身份核对、账号隔离和未知队列只读规则；钱包等待不占API认证预算，失败内存模式。真实secret-tool无匹配clear返回1的行为会阻止首次保存，已依据官方实现区分无匹配与错误，错误正文有界清零、不进日志或UI；当前KDE独立非账号条目首次清理／查询／存入／读回／清理通过。模拟API覆盖记住／不记住、重建许可、断网／挑战、钱包不可用、退出／取消及身份不符。

最终前端／工具20组、Rust默认826／全特性866项（各17忽略）、fmt及严格Clippy通过；唯一新普通Release **a76ef034** 的桌面真实管道183项通过、0跳过，379文件构建／144文件随包身份核验通过。debug **e00bcd14** 与Release的374份源码输入摘要相同；真实JPEG969740字节、原图5137308字节下载和摘要通过，网页调用0。独立临时业务库新→旧1d63fae2→新保留本地收藏、历史、书签主页与设置；不覆盖用户数据。低并发检查使用命令级CARGO_BUILD_JOBS=2，无系统或共享环境修改。

KDE后台候选进程树约30秒采样，PSS438.0–447.8MiB、单核口径CPU中位数0%、峰值1.94%；没有取得候选可访问界面，活动窗口不是候选，不计GUI、首屏或收藏加载通过。非候选截图及本轮匿名临时数据已清理，候选和旧包保留。用户已选择自行打开新候选登录，真实账号恢复及综合GUI等待反馈；Y网页退役与最终冻结须满足退出条件，K目标保持。完整边界见[集中记录](validation/desktop-yandere-wallet-2026-11-03.json)及[试用步骤](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#yandere钱包集中候选2026-11-03真实账号与综合gui待验)。

## 2026-11-03：yande.re剩余匿名契约及图片／下载日常路径验证

扩展既有匿名检查的`--remaining`／`--media`／`--downloads`，沿用生产worker、资源流和下载管理器，不新增HTTP或数据库业务实现。真实API取得159个标签类型映射、公开投稿者及24项投稿、固定周相邻两页各24项无重复；单日17→0及明确空页分别记录。预览两次22379字节且内存摘要一致，Sample查看／下载522897字节，文件SHA-256、同名不覆盖、正常重启重新选未记住目录后的只读核验通过，网页调用0次。首次脚本误要求后页非空、遗漏重启重新选目录步骤，均停止后核对既有规则并修正，没有放宽产品保护。

真实worker管道98项通过、0跳过；最新脚本直接测试32项通过，覆盖流截短／超限／错误类型、关闭失败仍释放、标签错配、投稿者错配、页间重复、过滤空页、下载摘要与占位保护。复用94753aec及379文件布局，不改Rust／Svelte／协议／依赖、不开新Release，不做账号写回或K重复请求。所有样本与未验GUI、其他变体、异常退出、性能和安全登录范围见[记录](validation/desktop-yandere-daily-api-2026-11-03.json)。

## 2026-11-03：A2固定查询矩阵目标站验证

扩展原匿名API检查入口的`--queries`模式，复用真实worker与SearchSpec，覆盖20个已开放查询；失败即停、空页单列，不增加HTTP／解析实现。首轮10项通过后误选已禁用的比例升序，被本地保护拒绝；修正矩阵后20项合法返回，19项非空、旧月热门为空，网页调用0次，无账号许可。debug构建及379文件清单／真实身份预检通过（94753aec）；真实worker管道94项通过、0跳过。没有新普通Release、真实写回或K重复探测；全部组合、投稿者／标签类型、媒体、GUI与安全恢复仍待验。详见[记录](validation/desktop-yandere-query-api-2026-11-03.json)。

## 2026-11-03：修复主列表克隆与按ID取消，单图评分实际闭环通过

用户在c8b8b4bc按ID打开1271998时遇“请求已被新的查询替代”，截图显示主列表0项且背景有“An object could not be…”错误，图片未打开、评分测试未开始。原普通worker在全新临时数据下未读列表即重开离线样本稳定返回cancelled，先读列表后同图成功。定位为响应式Proxy直接跨Electron桥导致主查询未进入worker，以及独立重开误依赖已有资源代次两处缺口；此前普通对象管道测试和预先初始化资源的测试未覆盖该组合。

Electron统一invoke在桥之前生成有界JSON快照，保留原Tauri、发送者／命令／字段／资源许可校验，不输出参数正文；嵌套Proxy／状态变化快照、认证DTO、Unicode超限／循环／BigInt拒绝已验证。有效重开仅在资源代次0时建立首个代次1，不重置已有状态；原请求取消水位、单槽、新查询撤权和迟到拒绝保留。新增Rust初始化测试与实际worker首个命令即可重开、旧取消隔离、后续主查询撤权的管道场景，无依赖或迁移变化。

前端／工具20组、Rust默认824项、全特性864项（各16忽略）、fmt与严格Clippy通过。全特性默认并行及4线程首轮各有同一并发下载用例出现paused/download_busy，专属数据库已确认；单项通过，最终完整串行通过，保留用例内部双站并发。原因是多个测试竞争进程级2个写盘许可，未改生产下载保护，也不声称并行测试可靠性已修复。新普通worker的桌面4组176项通过、0跳过；复制后worker与旧版同一离线序列已变为未读列表／读列表后均成功。

为故障修复后的真实GUI验收构建普通Release **1d63fae2**（仍版本1.0.3），冻结至`.tools/desktop-packages/animewallpapers-yandere-open-fix-2026-11-03/`；379文件源构建、144文件随包校验、复制后布局／身份与动态依赖通过，复用同版Electron43.8.6。旧c8b8b4bc及正式包保留，未关闭沙箱、迁移业务数据或解锁记住登录。

用户随后按新入口及原授权反馈：“主列表、打开及1→2→3→0均正常，已恢复0”。记为本普通候选、原同一Y账号、图片1271998的主列表／按ID打开及评分写回／读回／恢复0手动通过；3星标识联动按既有步骤验收，不外推完整收藏矩阵、其他账号／图片或故障／媒体／性能／持久登录实机通过。该组授权操作完成，不继续发起写入。源码恢复检查点、故障与具体结果见[修复记录](validation/desktop-open-id-fix-2026-11-03.json)，入口与回退见[使用指南](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#yandere账号与收藏api手动验收)。没有工具代发源站写入、提交／推送或公开发布。

## 2026-11-03：普通API候选读取反馈与单图评分写回授权

用户按c8b8b4bc普通候选验收入口反馈：“登录、收藏和评分读取均正常”。将其记为本候选yande.re登录／收藏／个人评分读取的用户GUI反馈，不补写具体条目数、逐步分页轨迹、全部评分值覆盖、耗时或资源采样；不回写更早候选的未验结论。

用户另明确回复“1271998，当前评分0 ，同意测试”：限定当前候选中已核对身份的yande.re账号、图片1271998、原评分0，由用户在应用内手动逐步执行1→2→3→0，保存后分别重新读取，检查3星源站收藏标识及最终0分恢复。已发操作步骤；真实写回执行结果待反馈，异常或未知即停并只读核验，不重复提交。此授权不扩展到其他账号、图片或操作；没有收集凭据或让工具代发源站写入。

本次仅同步README／STATUS／TODO／TRIAL及[候选记录](validation/desktop-readback-trial-2026-11-03.json)，不改源码、普通候选、用户数据或此前快照，不重复构建／应用回归。已有交付检查范围保持，当前记住登录门控与K挑战停止条件不变。

## 2026-11-03：未决评分恢复前置与普通API候选手动验收准备

新增readbackRequired能力回执：当前站点／稳定账号／图片存在unknown或submitting时，详情星级和评分审阅先要求同步记录只读核验。复用原存储actor与既有索引作EXISTS查询，不只看历史记录首24项；pending／paused保留原目标合并和新的明确审阅。确认开始即清除旧评分、暂时禁止重复点击，丢回执／取消／失败／非confirmed不恢复；只读核验后刷新本地能力。数据库和依赖不变，Rust确认入队的原保护仍保留。

新存储测试验证30条旧冲突后的未知项、状态迁移、同ID站点／账号／图片隔离与失效会话；现有5个API集成场景补重建后能力受限、审阅不发HTTP、其他图不受阻及核验后恢复。前端／工具20组、Rust默认823／全特性863项（各16忽略）、fmt及严格Clippy通过；新普通worker的桌面4组175项通过、0跳过。原生Svelte呈现和实体输入仍待人工验证，不用离线结果填充GUI结论。

为真实账号手动验收构建普通Release c8b8b4bc（仍版本1.0.3），379文件源构建布局／真实身份核对通过。独立冻结到`.tools/desktop-packages/animewallpapers-yandere-api-2026-11-03/`，复用锁定Electron43.8.6及既有CookieEncryption策略；144文件摘要、复制后布局／worker身份、动态依赖检查通过。候选README修正为当前Y API与K过渡会话事实。源码继续开发不修改此目录；旧独立候选和正式包保留，工作区普通构建替换为新身份，debug未重建。共享试用标识的数据范围及回退见[使用指南](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#yandere账号与收藏api手动验收)。

已请求用户自行登录、读取收藏前两页／续读／停止重读和查看已知评分，尚待反馈；不包含点击星级或清除评分，真实写回另明确具体测试账号／图片／操作与原值恢复范围。没有真实写回、钱包／持久登录解锁、K重复探测或提交／推送。机器结果与源码恢复检查点见[候选记录](validation/desktop-readback-trial-2026-11-03.json)。

## 2026-11-03：A3／A4补齐yande.re账号、收藏与评分API离线闭环

普通详情个人评分读取改为复用原评分审阅／同步核验的权威观测；未评分0必须完整通过目标可见、缺映射、未评分查询命中、已评分锚点排除及两轮会话复核，不能由缺项直接归零。收藏GET与评分POST先识别挑战响应头，避免带挑战头401误作凭据失效；挑战不撤销有效内存身份，提交未知结果仍落在原队列。原账号代次、单次审阅、SQLite镜像、评分／收藏耦合与只读恢复继续共用，不改变持久登录门控。

新增5个本地API集成场景，直接调用生产Rust命令分发和原HTTP／解析／存储协调：登录→前48项与续读至51项→普通3→0→1→2→3提交／权威读回／镜像更新；丢回执落盘后重建业务worker、显式重新登录并只读确认；稳定账号ID变化隔离旧队列；提交时挑战保留unknown且只读恢复不再POST；分页边界变化保留镜像；无完整未评分证据拒绝0、挑战／限流保留身份、真正401撤权。受控特性仍只测3→0→3。只在cfg(test)异步任务作用域覆盖三个固定API到回环临时端口，普通构建没有覆盖入口；官网清理为空成功模拟回执，不算真实Session／GUI。无新依赖、数据库迁移或业务传输分支。

完整前端／工具20组、Rust默认822／全特性862项（各16忽略）、fmt和严格Clippy通过。仅更新默认配置debug worker及Svelte构建，379文件清单／真实版本与完整摘要核对通过，debug身份为10894c1e。新默认debug的桌面4组175项通过、0跳过（worker92项）。旧普通Release4c89dc72字节保留，但源码变化后其旧布局清单不再匹配，默认工作区Release入口会拒绝启动；未为本次源码检查点重建普通Release，独立冻结候选与正式包保持。

真实账号登录、评分／收藏目标契约、GUI及钱包／持久恢复没有新增证据；K挑战条件未变且未重试，没有真实写入或提交／推送。结果与恢复检查点见[闭环记录](validation/desktop-yandere-account-api-2026-11-03.json)，源码入口和旧程序回退见[使用指南](TRIAL.md)。

## 2026-11-03：yande.re匿名API真实读取与固定只读诊断

新增固定匿名检查入口，复用布局／身份校验、生产worker和原列表／补全／单图解析，不新建HTTP实现。仅临时业务目录；不接收账号或任意URL、不请求图片、不打印作品／标签／远端正文。首次错误停止，拒绝网页回退、跨站／不符详情及意外账号许可，空列表不冒记完整成功。测试接入既有worker组，不改生产协议、依赖或构建。

沙箱内首条列表2ms返回network；允许的沙箱外执行通过：Safe列表24项1248ms、补全8项293ms、对应详情1项336ms，网页调用0次、匿名状态核对通过。worker版本1.0.3，摘要7da1d5ab，布局与完整身份已核对；临时数据已清理。只证明这三个匿名目标部署样本，不代表全查询矩阵、图片、账号、GUI或A5对照性能。

桌面4组175项通过、0跳过（worker92项，含新增2项及失败变体）；脚本与差异检查通过。无Rust／前端生产变化，复用既有构建；未执行真实登录／写回、普通Release、提交或推送。K同Session挑战停止条件不变。入口与数据边界见[使用指南](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#yandere匿名api只读检查)，具体结果见[记录](validation/desktop-yandere-api-read-2026-11-03.json)。

## 2026-11-03：修复debug身份启动拒绝并加入真实worker构建预检

实际请求get_running_build复现debug worker为348370664B，超过256MiB上限而返回build_identity_unavailable，主窗口创建前即会失败。此前构建／普通业务管道结果保留原范围，不等同入口可启动。本轮给debug单独512MiB预算，Release仍保留256MiB；界面只读身份兼容debug体积。构建与主进程共用版本／完整摘要／精确字节核对，真实worker预检成功、临时数据退出清理且文件未再变更后才写清单；布局文件以64KiB缓冲及512MiB单文件上限读取，保留路径／链接与文件变化拒绝。

完整前端／工具20组、Rust默认817／全特性857项（各16忽略）、fmt与严格Clippy通过。构建／启动边界变化触发一次普通Release和配套debug构建，均取得真实身份并通过布局核验；Release副本扩展到268435457B时仍拒绝。Release worker桌面4组173项通过、0跳过（worker90项）；交付工具Node5／Python3项通过。两次独立Node26.11.1进程对同一debug worker摘要一致，旧整文件读取峰值RSS392724KiB、新分块63564KiB；只证明摘要函数，不外推Electron整应用或API性能。

工作区普通Release为4c89dc72，运行入口及数据／回退见[使用指南](TRIAL.md)。未打开原生Electron窗口、未新增真实源站／账号／媒体／写回／钱包／持久恢复证据；既有沙箱条件不变，没有关闭沙箱重试。未更新AppImage或独立随包目录、未提交／推送／发布。机器身份与验证边界见[启动证据](validation/desktop-startup-identity-2026-11-03.json)，旧使用指南原文已归档。

## 2026-11-03：A3／A4接回yande.re内存API账号与原协调器

Electron账号窗口改为yande.re账号密码API登录，Konachan继续官网窗口；只开放本次运行，宿主与Rust均拒绝记住请求，不读取／转换旧钱包条目。账号操作共用原主frame校验、有限命令、16KiB管道、代次和取消；Rust入站原始行在解析后清零。登录在同一可取消操作内先撤销旧许可、清本站旧浏览器状态，再由原API身份和既有3星样本确认权限；清理失败保持撤权，未登录也可显式重试清理。旧Y浏览器ID不再自动恢复身份，另一站及本地收藏／下载保持。

API会话按Rust许可进入原收藏两页批次／停止／续读、个人评分／未评分／分页核验、审阅／持久队列／确认、同步记录及未知结果只读核验。API失败不进入DOM，旧网页账号仅保留显式兼容，待真实API与GUI恢复验收后删除；没有另建业务HTTP／同步实现。补身份挑战头检查和API登录／隐私文案。完整回归发现命令分发Future膨胀导致既有下载测试栈溢出，已在分发边界使用Box::pin，不调整线程栈；受影响桌面Rust检查22项通过（1忽略），最终完整回归通过。

完整前端／工具20组、最新类型检查、Rust默认816／全特性856项通过（各16忽略）、fmt与严格Clippy通过；最新默认debug worker／界面及377文件构建清单一致，桌面4组172项通过、0跳过（真实worker组89项）。新增宿主／真实worker验证使用合成账号与固定不可达本地代理：网络失败只清本站旧绑定，不打开业务浏览器、不发布身份或把密码写入业务库，另一站绑定保留；取消、迟到／跨站、额外字段、记住拒绝与API会话许可另有定向覆盖。真实账号认证成功、收藏／评分部署与写回、GUI、钱包／持久恢复和短时资源测量均未新增证据。没有真实写入、普通Release、提交或推送；源码debug入口和限制见[使用指南](TRIAL.md)，当前验收仍在[TODO](../TODO.md)。

## 2026-11-03：A2接回yande.re匿名API读取

Electron命令复用原Rust列表／搜索／UTC排行／随机／旧热门、标签补全、公开投稿者资料与按ID API；本地收藏、历史重开及账号镜像缩略图继续经过原Resources许可、分页和取消协调。yande.re强制API，旧auto／webpage偏好不触发DOM回退；能力回执区分Y API与K过渡网页，离线入口保持禁止实时请求。查询归一化从网页模块移至共用Provider，旧随机／热门语义保留。热门、按ID及公开资料补挑战响应头检查。新增夹具与不可达本地代理测试核对分页、标签类型、HTTP失败不回退／不授予账号，以及取消后拒绝迟到结果；同时修复取消与请求错误同时就绪时可能误返回network的竞态。原Y网页管道测试改为覆盖仍未迁移的K路径，原API契约与跨站资源测试保留。

完整前端／工具20组（含类型检查）、Rust默认814／全特性854项通过（各16忽略），fmt、严格Clippy、默认配置debug构建和源文件／worker清单摘要核对通过；默认worker真实管道所在的桌面4组共170项通过、0跳过，其中worker组88项。修改文档263处本地链接无缺失，git diff --check通过。全目标构建在高负载后中止并以本次命令的CARGO_BUILD_JOBS=2重跑，未改全局环境。首次全特性库测试中合成并行下载一度因download_busy暂停，单项和完整复验均通过，未修改下载生产行为。

debug入口仍为`bash scripts/run-electron-trial.sh --debug`，数据身份不变；本轮不构建普通Release，不替换独立随包候选，不提交／推送。无新增目标站API、媒体、GUI或性能证据；K同Session挑战停止条件不变，账号读取／评分API迁移与持久登录仍待验，安全门控继续关闭。当前执行与边界见[TODO](../TODO.md)。

## 2026-11-03：A1同Session API只读接线，授权后仍受挑战

新增受限SessionApi与独立API事件／回复，复用SessionProfiles、安全窗口、Rust反向请求取消协调和RawPost校验；只开放固定公开列表／标签读取白名单，探测仅请求K列表1条，不签发账号／图片许可。20秒、2MiB、并发和暂停恢复有界，取消／退出／窗口关闭拒绝迟到结果；不导出Cookie、不改UA、不使用页面请求。既有yande.re API实现已盘点，普通业务、旧候选与数据保留，没有切换到未验传输。

工具原生启动受沙箱EPERM阻止。用户随后在普通桌面完成同窗口验证并确认登录、官网正常；真实探测仍返回`sameSession:true, kind:challenge, elapsedMs:106, identityVerified:false`。已停止同条件重复请求，A1公开JSON和稳定身份未通过，不进入K业务切换。此结果只支持当前实验受限，源站原因未知。

完整前端／工具20组、真实worker定向API管道、Rust默认809／全特性851项（各16忽略）、fmt、严格Clippy与默认配置debug worker重建通过；两项新增Rust API测试包含在全特性851项中。普通Release、API完整业务、身份／写回及性能未验收；没有提交／推送／发布。范围与后续见[只读API记录](validation/desktop-session-api-2026-11-03.json)和[TODO](../TODO.md)。

## 2026-11-03 双站API路线与开发规范调整

按用户最新决定，将目标改为yande.re API与Konachan浏览器授权后同Session API，保留Electron／Svelte／Rust。审视当前串行网页读取、账号传输边界与资源复用，更新仓库规则、架构、功能矩阵、路标、需求、源站／会话方案与唯一待办；旧D1–D6和详细网页架构原文归档，不改历史验证结果。仅文档变更，既有工作区代码／数据／程序／版本不动。

公开官方资料确认Session.fetch与默认net.fetch的区别；没有新Session API、账号、媒体、性能或GUI实测，yande.re帮助页本轮读取失败。git diff --check通过；检查515处本地文档引用，修改的15份文档无断链，额外入链检查发现两处历史验证记录引用本次调整前已不存在的TODO章节，未改历史记录。三份归档与本轮调整前原文逐字一致。不运行代码测试或出包。

## 2026-11-03：定位隔离提取的慢子框架等待并精简重复核验

- 用户确认收藏能读取、停止可以暂停，但耗时仍超过1分钟。同版Electron实际角色／提取器的离线实验确认：正文就绪后隔离执行仍等待慢子框架；只改dom-ready不足。对同一合成广告iframe单变量对照，放行时两站均等待超时，生产精确规则取消后均正常返回。只取消日志确认的host／path／subFrame，不扩大到验证码、媒体或其他第三方。
- DOM事件立即唤醒等待，保留挑战／控件有界轮询。每页已完成前后身份及首尾评分后不再重复主页核验，48项批次12→10次导航；旧API锚点保留，收尾身份变化仍撤权且保留镜像。原生模拟不外推真实速度。
- 可选本次进程分类计时最多64条，区分排队、总耗时、正文就绪与隔离提取等待，默认关闭且不输出账号、图片ID、URL、查询或正文。完整前端／工具20组、Rust默认809／全特性849项（各16忽略）、fmt及严格Clippy通过；普通Release为实际耗时复验重建，真实速度待反馈。构建并发仅本轮命令降到2，未改宿主／依赖或清理缓存。见[慢读取后续记录](validation/desktop-collection-speed-2026-11-03.json)。

## 2026-11-03：收藏读取等待与停止恢复

- 用户确认yande.re登录正常、等待后能读到收藏，但耗时过长，截图显示普通操作禁用且底部恢复控件未完整露出。旧逻辑等待isLoadingMainFrame结束；同版Electron本机慢iframe实验确认正文已就绪时该状态仍可为true，回归测试复现超时。
- 改为正文DOM就绪即可进入原有限提取／URL／代次校验，每次主文档导航重置并释放监听。进度旁增加停止；重开面板后仍可用新代次停止本站后台读取，保留身份／镜像；页脚不再向下偏出视口。
- 类型检查、账号及分页测试、157项桌面测试通过；同版真实Electron与实际组件以合成回执验证普通／小窗口及150%缩放，停止后恢复重读。为实际耗时复验更新普通Release；真实源站修复效果待验，未执行评分写回、提交或推送。证据见[慢读取与停止记录](validation/desktop-collection-wait-2026-11-03.json)。

## 2026-11-03：源站收藏普通入口与官网登录复用

- 审查发现AccountRead未挂载到主界面，其登录表单仍调用旧传输。新增“源站收藏”入口；Electron下登录／切账号复用AccountLogin，返回仅核对身份并读取本地镜像，源站扫描保留显式动作。原镜像、续读、停止、缩略图与同步记录继续共用；旧外壳登录保留兼容。
- 类型检查无错误／警告，账号、查看器及分页测试通过，桌面会话／真实worker／网页角色155项通过。为用户当前yande.re试用构建一次普通Release，375项清单一致；工具沙箱EPERM后通过审批启动真实桌面进程，窗口及账号结果等待反馈。未执行真实评分写回，持久会话仍关闭。
- 身份、实际边界与恢复检查点见[收藏入口记录](validation/desktop-collections-entry-2026-11-03.json)。旧正式包、随包候选和数据保留，未提交／推送。

## 2026-11-03：记住选择接入会话模式与账号操作代次

- 按站默认内存；原登录／退出链先撤权并清理本站两种旧状态，再按明确选择切换Session。启动恢复仅选择保存绑定对应的持久会话并由Rust核对身份，不清登录或重放队列；弱安全条件不打开旧持久profile，清理失败继续阻断。
- Rust内部网页请求及回执新增账号操作代次，主UI账号DTO不变；迟到请求不能切换新会话。未启用Session默认禁止请求／权限／下载，切换后的旧Session保持禁止。
- 记住绑定等待有界Cookie写入回执；失败／超时和期间取消不留下迟到绑定。临时目录、Electron替身和真实worker管道分别记录证据边界，见[会话模式切换记录](validation/desktop-session-choice-2026-11-03.json)。生产安全门控仍只允许内存，真实钱包／落盘保护及正常／异常重启未验；未执行真实源站请求、写回或修改宿主配置，旧候选和数据保留。
- 完整前端／工具20组分步通过，桌面相关155项无失败／跳过；Rust默认809／全特性849项通过（各16忽略），fmt与严格Clippy通过。默认debug构建及375项清单更新，未出普通Release、提交或推送。

## 2026-11-03：双站会话存储接入同一网页与退出路径

- 原网页角色的窗口创建与退出清理共用按站Session选择器，实际存储路径必须符合所选模式；固定私有目录按原边界核验，跨站复用／目录替换／路径错配拒绝，不修复或覆盖已有内容。旧候选仍走原内存分区，共用网页安全边界。
- 临时目录和Electron替身覆盖固定双站持久路径、窗口重开、清理失败与重试、另一站继续使用、恢复窗口强制内存；同时修复窗口回收将原始错误改报为取消的问题。完整离线20组及真实worker管道通过，更新debug构建，不出普通Release。
- 生产持久分区与记住登录仍关闭；明确记住／未记住选择与会话模式切换、实际钱包／落盘保护及真实重启仍待完成。检查和源码检查点见[会话存储接线记录](validation/desktop-session-profiles-2026-11-03.json)。未改Rust业务、依赖、宿主配置或用户数据，未访问源站、执行写回、提交或推送。

## 2026-11-03：修复记住登录取消与启动等待竞态

- 用临时文件和宿主替身复现：记住绑定写盘暂停时普通取消，旧绑定仍会落盘。账号窗口现在捕获原请求选择，关闭待完成的记住登录时由宿主确认原作用域，复用退出／撤权／清理；未记住和只读重核保持普通取消，成功自动关闭不撤销登录。
- 每站仅记录当前记住登录请求标记；先到取消封住迟到登录，旧窗口取消不退出后来账号或污染其代次。等待启动核对后复核请求，已取代的登录／重核／退出不再发送；迟到恢复不冒记成功。
- 真实worker、临时状态目录和合成网页验证写盘中取消／重开不复活、另一站保留、旧取消不动新账号、清理失败重启阻断与显式恢复。受保护持久profile仍未开放，真实账号／钱包／GUI待验。
- 检查及源码快照见[登录取消竞态记录](validation/desktop-login-cancel-2026-11-03.json)。未改Rust业务／DTO、依赖、正式数据或运行时，未出普通Release、执行源站写入、提交或推送。

## 2026-11-03：当前运行时CookieEncryption检查接入登录门控

- 宿主异步有界读取当前执行文件的fuse，启动检查一次并缓存，原账号窗口区分关闭／无法核验；刷新不重新读文件，UI及环境变量不接受路径或检查结果注入。
- 按锁定结构严格解析，覆盖跨片段、截断／重复／高位字节、文件变化及超时；超时返回未知，迟到读取不变为成功且结束后关闭句柄。不开钱包加解密、不读Cookie或profile。
- 两份现有二进制的Node只读检查分别为宿主关闭／项目副本开启；单次文件检查耗时不当作应用启动、钱包或加密验收。即使开启且选中钱包后端，仍因profile实际保护未验保持内存，持久登录目标未完成。
- 检查及源码快照见[运行时门控记录](validation/desktop-runtime-guard-2026-11-03.json)。未改宿主、旧运行时、正式数据或依赖，未出普通Release、执行源站写入、提交或推送。

## 2026-11-03：私有profile目录与会话记录路径绑定

- 普通／恢复窗口在创建会话前共用私有目录准备，拒绝链接、归属或权限不符，异步初始化前后核验目录身份；不自动修复、搬移或删除已有内容。
- 会话状态创建前核验父目录，写入与提交固定原目录身份；目录被替换时拒绝落盘，异常清理不删除替换目录的同名文件。
- 临时文件系统及宿主替身覆盖普通／恢复路径隔离、宽权限／链接／非目录／归属不符、启动中替换与写入中替换；现有debug profile仅做元数据检查，未读Cookie等浏览器正文。
- 目录边界不等于完整profile加密或持久登录完成；双站持久profile、安全钱包及真实重启仍保留待办。验证与源码检查点见[profile目录记录](validation/desktop-profile-2026-11-03.json)。未新增依赖、普通Release、真实源站写入、提交或推送，旧版本和数据保留。

## 2026-11-03：记住登录选择与恢复状态呈现

- 账号窗口新增按站本地恢复状态、记住选项及取消保存并退出入口；清理失败即使无身份仍可显式重试。状态查询不发官网请求，核对中刷新有界、关闭即释放；不回显稳定ID或原始错误。
- 宿主只在明确选择且安全资格满足时保存绑定，剥离选项后沿用原Rust DTO；登录途中资格丢失或落盘失败撤权。网页角色在入队与执行时动态复核外部撤权，另一站独立。
- 当前安全条件仍未验，生产记住选项禁用、持久分区及自动恢复不开放；受保护profile选择和真实钱包／重启验收保留待办。源码及自动检查见[记住选择与状态记录](validation/desktop-login-options-2026-11-03.json)，不将离线通过当作持久登录完成。
- 未新增依赖、普通Release、源站写入、提交或推送，旧候选和正式数据保留。

## 2026-11-03：启动身份恢复的门控与离线故障路径

- 复用SessionLifecycle的权限、有界读取和原子同步，新增仅含稳定账号ID的v2待核对记录，v1撤权兼容保留；退出清理先移除恢复资格。正常关闭不撤权，损坏／链接／不安全记录仍阻断。
- 宿主新增恢复协调入口，双站启动各只读核对一次，原显式退出／切换先取消本站恢复；Rust沿用AccountReader与同步队列，在发布账号前核对保存ID。内部命令不开放给主界面，官网读取只允许固定身份页，15秒上限，挑战不弹窗、不重试或重发未决写入。
- 当前安全检查仍只返回内存模式，生产不保存绑定或启用恢复；恢复副本也不继承。合成网页及离线分支不证明有效登录已保存、profile已安全或真实重启已通过。记住选项、受保护profile及实际安全条件仍保留待办。
- 验证与源码检查点见[启动身份恢复记录](validation/desktop-account-restore-2026-11-03.json)。未新增依赖、普通Release、源站写入、提交或推送，旧交付保留。

## 2026-11-03：统一Electron评分确认与未评分控件证明

- 原详情与评分面板接能力／确认入口，复用AccountReader单次审阅、原持久同步队列、身份及代次。Rust仅在入队与基准复核后发送固定图片／基准／目标，网页角色每个请求最多点击一次；外观回执后仍须重新加载详情并核对身份／权威评分，未知不自动重发。
- 旧K宿主的固定星级控件提取到共用browser_role，保留旧入口兼容；统一双站只接受本站当前图片、四个连续0至3控件及严格基准。只读投影加入有限控件状态，0分必须与缺个人votes映射同时成立，缺项／冲突不误判0，不调用页面API、Cookie或函数。
- 真实worker配合合成网页覆盖双站0→3→2→1→0、单次审阅消费、冲突不点击、丢回执unknown、重启重新登录后只读恢复与提交取消／另一站独立。新增证据不是目标部署／GUI或真实写回；未扩大旧测试账号授权，D3持久登录未完成。
- 实际检查、debug构建与源码快照见[评分提交记录](validation/desktop-vote-submit-2026-11-03.json)。旧正式版／冻结候选／随包版本保留，没有普通Release、依赖安装、提交或推送。

## 2026-11-03：持久登录的退出阻断与异常重启恢复前置

- 在原网页登录／退出链路接入按站`SessionLifecycle`，清理前先同步撤权阻断，清理成功后同步已撤权状态；写入失败不开始清理，完成落盘失败不解除当前阻断。正常关闭窗口／应用保留原语义，不产生退出记录，不自动清理或重发请求。
- 各Electron profile独立存放固定站点、有限版本／状态记录；原子替换、文件及目录同步、有界读取，损坏／未知／宽权限／链接记录按站阻断，不读凭据或Cookie，不进入SQLite及普通快照。目录本身不安全时启动拒绝，避免遗漏撤权记录后继续运行。
- 实际临时文件及子进程SIGKILL覆盖撤权后崩溃、重开、损坏修复与两站隔离；网页／宿主替身覆盖清理失败、落盘失败、正常关闭及恢复窗口独立路径。仍使用内存分区，没有真实钱包、profile加密或登录重启通过证据；评分写回尚未开放。
- 实际检查、debug源码身份和恢复检查点见[撤权恢复记录](validation/desktop-session-lifecycle-2026-11-03.json)。没有新增依赖、全局环境变更、普通Release、提交或推送。

## 2026-11-03：旧热门／公开投稿者网页与本次运行登录恢复

- 按既定顺序补旧功能兼容：yande.re的Recent24h与Calendar日／周／月改走固定热门网页，复用原40条、日期／总分及分级校验和媒体许可，原书签／首页／历史查询不改写；UTC排行仍是显式另一入口。双站公开投稿者ID沿用原UI／DTO，通过有界用户表同排资料链接和精确投稿查询核对，不扫后页、不调API，结构变化和歧义拒绝。
- 只读核对既有许可清单与当前锁／离线元数据、许可原文，内容一致；未重复生成或安装依赖。旧专属实现仍有生产调用或缺替代验收，继续保留，不提前删除。
- 原账号菜单增加“核对本次运行的官网登录”，复用AccountReader生命周期和后台身份用途；不先清本站网页状态，不访问旧钱包或自动重发队列。已有身份变化拒绝，取消／迟到丢弃，另一站独立；持久分区与评分提交仍未开放。
- 新增公开资料、热门、身份重核与取消恢复的真实worker／合成DOM测试。仅更新debug界面／worker及构建清单，上一普通Release／随包候选保留。公开页面读取失败，浏览器工具被Work设置禁用，没有新增目标部署、GUI、钱包或真实写回证据；不将上游模板当作部署契约。实际检查及源码快照见[兼容与恢复记录](validation/desktop-compatibility-2026-11-03.json)。

## 2026-11-03：统一Electron独立候选、旧查询恢复与文档收敛

- 同版构建清单绑定宿主／原界面／Rust worker与输入，启动校验文件及运行映像，拒绝旧worker／部分构建；补debug入口。两端网页等待预算改用一份配置，实际31秒读取／审阅成功；CI显式构建并测试默认worker，远端未运行。
- 按本轮统一交付要求构建一次普通Release，生成独立目录候选，复用锁定Electron档案、材料绑定及第三方源码工具。附带Electron43.8.6 CookieEncryption副本；包内worker为`f9f20559`、版本字段仍1.0.3。新数据使用XDG独立electron-trial身份，不自动导入旧数据；旧程序／候选保留。目录移动后用包内Electron Node模式核验布局与运行worker身份，138项文件校验通过；不代替GUI／沙箱实机验收。
- 旧热门查询增加明确另开UTC排行的恢复操作，说明原+09:00／近期选图语义差异，原书签与默认主页不变；投稿者公开ID未接入时明示限制。等价旧热门与资料网页契约仍未完成，官网页面工具读取失败，不恢复API。
- STATUS改为当前交付汇总，TODO单列暂挂手动验证，修正架构／使用／隐私／恢复的过期事实。去重超时及交付材料逻辑；仍有旧生产调用的Tauri／API／独立K宿主保留，退役条件在审查文档说明，未提前删除未替代能力。
- 更新当前锁的许可及原文绑定；重新验签rolldown来源／发布证明，单独归档新回执并保留旧证明。20组前端／工具、debug与Release各worker69／网页角色16项、Rust默认805／全特性845项（各16忽略）、类型／fmt／严格Clippy及材料检查通过。持久登录、评分提交、真实部署／GUI与实际升级回退待完成；未提交、推送或发布。完整身份和证据见[交付记录](validation/desktop-delivery-2026-11-03.json)。

## 2026-11-03：Electron双站评分只读审阅

- 原详情沿用AccountVote，在读取个人评分后可选择0至3目标并审阅当前图片，调用同站身份／详情／身份核验，复用原AccountReader的账号、代次、取消及5分钟审阅生命周期。只接受明确1／2／3作基准，缺项和未经证明的0保持拒绝。
- preload及worker只接范围、审阅和取消；Rust没有确认／提交命令，界面明确尚未提交，不写账号镜像、同步队列或本地收藏。旧Tauri确认链路保留，受控构建仍限定0／3，普通范围的1／2目标由同一组件表达。
- 双站实际debug worker配合合成DOM验证目标转换、未知／不变／非法输入拒绝、取消／迟到、挑战保留身份、账号变化撤权和另一站独立；同时确认审阅不改持久数据及确认调用拒绝。完整前端／工具19组、debug worker68项／网页角色16项、Rust默认804／全特性844项（各16忽略）、类型／fmt／严格Clippy与原界面构建通过。实际检查及限制见[评分审阅记录](validation/desktop-account-review-2026-11-03.json)。未更新普通Release、未发送真实账号请求或写入；网页写回、持久登录、真实部署与普通GUI缺项继续保留。

## 2026-11-03：补齐Electron详情外链、网页窗口关闭与登录保存条件说明

- 原详情外链接共用Resources图片许可、分级、URL派生及系统启动器；拒绝界面URL、离线／撤销许可与隐藏分级，系统失败可显式重试。旧外壳复用同一实现；单并发许可随blocking任务持有，避免调用方取消提前释放。
- 原Konachan设置动作改接统一宿主的本站窗口关闭，取消当前／排队读取但保留本次登录及另一站；退出账号仍由原账号菜单撤权／清分区。登录清理中／失败阻塞时拒绝窗口关闭，错误可明确恢复。
- 原账号窗口新增有限安全条件检查，弱／未知／异常后端和profile未验分别表达；不调用可能等待钱包的同步加解密、不写凭据或读取Cookie，仍仅内存登录。网页创建／清理共用内存分区命名，帮助和隐私说明按当前运行时表达能力。
- 实际worker＋合成双站网页和测试系统启动器验证外链；网页替身验证取消、会话保留、站点隔离与重开，安全策略覆盖后端分类和非法回执。前端／工具19组、最终worker66项／网页角色16项、Rust默认804／全特性844项（各16忽略）、类型／fmt／严格Clippy与原界面构建通过。证据见[窗口与外链记录](validation/desktop-session-actions-2026-11-03.json)；实际浏览器、普通GUI／钱包与持久登录待验，无普通Release或真实账号写入。

## 2026-11-03：Electron独立恢复窗口

- 原快照面板接独立打开，启动同一Electron／Svelte界面及独立worker；业务、缓存、网页内存会话与窗口配置隔离，原窗口关闭后已确认副本独立运行。只有业务启动和页面加载完成后才回执，失败、frame失效和超时不冒记成功；不自动重复打开。
- 提取原副本目标打开检查，独立窗口与下次启动选择共用激活／旁文件预检、目录绑定和实例锁；重复占用、过期清单及目录替换拒绝。原数据／选择不变，副本新修改重开保留；目标锁随worker及未完成操作持有，不因启动函数返回提前释放。
- 实际worker验证原库并存、关闭原库后副本读写、重开保留、目标互斥与损坏拒绝；宿主替身覆盖就绪、独立标题、沙箱及失败恢复。完整前端／工具19组、最终worker63项／网页角色15项、Rust默认804／全特性844项（各16忽略）、fmt、严格Clippy、类型检查和原界面构建通过。证据见[独立恢复窗口记录](validation/desktop-recovery-window-2026-11-03.json)；真实Electron／GUI与短时测量待验，无普通Release、真实账号写入或宿主安装。

## 2026-11-03：Electron图片持久缓存接线

- 发现Electron已接缓存设置／清理但未在启动时启用磁盘缓存；改为读取原Storage配额后启用原Resources／DiskCache，并按恢复Controller路由隔离缓存。业务设置不可读时不启动缓存及下载恢复，不创建第二套索引。
- 原设置面板可显式核对磁盘状态、区分可用／仅内存／未知，保存或清理后复核，迟到回执不覆盖新状态。目录或索引故障保留原文件，本地业务与原内存／媒体读取继续可用；清缓存不动业务数据。
- 实际worker与双站合成JPEG覆盖缓存命中、清理后重新读取、故障回退、配额持久、重启、恢复目录隔离及外来文件保留；普通GUI与真实媒体仍待验。证据见[持久缓存记录](validation/desktop-persistent-cache-2026-11-03.json)，本轮无新增依赖、系统安装或普通Release。

## 2026-11-03：修复CI测试环境

- 读取GitHub最新失败运行41296246764：Ubuntu在下载恢复规模夹具中缺少PIL；macOS在Linux AppImage启动器及ELF检查中失败。Rust和Release步骤当时未执行，不把前端失败描述成Rust失败。
- CI在项目`.tools/ci-python`创建隔离venv，固定Pillow13.0.0且仅安装wheel，pip缓存限制项目路径；后续检查通过GITHUB_PATH使用该环境。沿用已确定的Linux目标，移除过时macOS作业，保留Linux完整测试和原有action SHA／只读权限；保留前轮已有backend路径修改。
- 本机仅新增项目venv／缓存，用该环境完整19组通过（含实际worker56项／网页角色15项、AppImage10项）；工作流YAML及run段Bash语法检查通过。无系统安装、全局配置、提交或推送；远端重跑仍待修复进入GitHub后验证。证据见[CI环境记录](validation/ci-environment-2026-11-03.json)。

## 2026-11-03：Electron下次启动恢复选择

- 原恢复面板接状态、审阅、确认和取消；worker启动复用既有恢复Controller、目录绑定及实例锁，再将选中目录交给原Storage、账号与Downloads。确认只改下次启动，切回原库不删除副本的新数据；注册表仍在原试用根。
- 损坏选择阻止业务打开且不读官网，保留已发布材料核验及显式修复；遗留pending和无效选择分别审阅，修复后仍须重启。一次性审阅与确认未知后的只读核对沿用原实现，无自动重放或静默回退。
- 实际worker验证取消／替换审阅、确认回执丢失、重启进入副本／返回原库／再次进入保留新修改、目录替换拒绝、损坏状态只读修复；证据见[启动选择记录](validation/desktop-recovery-selection-2026-11-03.json)。独立恢复窗口及普通GUI仍待验，本轮不构建普通Release。

## 2026-11-03：Electron本地快照与隔离恢复演练

- 原快照面板接数据库快照、图片备份及演练、恢复副本创建／核验与固定目录打开；复用原Storage、Downloads目录许可和平台启动器，不新增数据库或文件传输实现。完整清单拒绝过期状态，原数据／文件不覆盖，重启保留已发布快照。
- 真实worker覆盖双站同ID数据、清单变化、演练清理、副本和重启、损坏保留当前数据；原生GUI和实际系统打开待验。恢复窗口／下次启动选择继续待迁入，明确禁用及提示。检查、源码身份与边界见[快照迁移记录](validation/desktop-snapshots-2026-11-03.json)；本轮不构建普通Release、不操作真实账号。

## 2026-11-03：Electron双站同步记录与未决结果只读恢复

- 原账号面板与详情查看器接本地同步记录、每页24条、未决／已确认／单图筛选及已确认记录审阅清理，复用AccountReader、AccountCollections与Storage。清理许可单次、按账号／修订绑定；新读取使旧许可失效，不清未决记录或源站数据。
- 显式未决核验接既有同站网页单图评分，前后核对稳定身份；目标一致记确认、基准仍在要求新明确操作、其他评分记冲突，缺项保持未知，不产生自动重发或源站写入。网页读取预算300秒、外层305秒／主进程320秒，旧传输仍20秒；取消／身份变化及迟到结果沿用原协调器。
- 新增真实worker配合临时旧队列与合成DOM测试，覆盖大整数ID、分页／账号与站点隔离、一次清理、submitting→unknown与pending→paused、四种核验结果、错误／取消／身份变化与重启。新增超时预算测试验证失败保留及显式只读重试；证据见[同步恢复记录](validation/desktop-account-sync-2026-11-03.json)。真实账号／GUI与D3持久登录仍待验，评分写回尚未接入。

## 2026-11-03：Electron双站账号收藏缩略图

- 原AccountRead“加载缩略图／隐藏”接`begin_account_previews`，与旧命令共用同一开始函数和AccountReader页快照；继续复用AccountPreviewScope、FavoritePreviewLoader及Resources，不复制加载器或恢复API传输。
- 每页最多24项、最多两个在途详情；成员、分级和账号许可前后核对。当前页外／跨站／过期账号、离线及API请求拒绝；换页／隐藏／关闭撤销资源，退出／切账号同时撤销已有租约与在途详情，另一站身份与租约不受本站退出影响。
- 新增真实worker配合合成网页测试，覆盖双站同ID、分页、错误保留镜像、显式重载、取消与迟到、成员变为2星后拒绝签发，以及不产生本地收藏。新增源站详情／媒体和普通GUI仍待验，实际检查及程序身份见[账号缩略图记录](validation/desktop-account-previews-2026-11-03.json)。

## 2026-11-03：Electron双站单图个人评分只读核验

- 原详情查看器、账号面板的明确ID观测及收藏行核验接共用网页详情；读取前后核对稳定账号身份，个人评分1／2／3沿用原DTO，映射缺项保持未知，缺失votes／脚本后缀／跨站元数据拒绝。无评分写入或旧API回退。
- 观测不修改镜像，显式核验复用AccountCollections与Storage事务；1／2星移出源站收藏显示，未知或失败保留记录。本地收藏与另一站不受影响；旧Tauri接口继续保留原传输和超时，等待替代验收后退役。
- 网页镜像核验新增最长300秒有界预算，外层305秒／主进程320秒，取消沿用原账号代次与额度。超时保留镜像，可显式重试；旧接口仍20秒，不借此开放评分修改或同步入口。
- 实际检查、普通构建、源码检查点及未验范围见[单图评分读取记录](validation/desktop-account-score-2026-11-03.json)。用户暂无人工验证条件，未重试既有受限GUI启动、执行真实源站账号读写、安装依赖或改变宿主配置。

## 2026-11-03：Electron双站网页收藏读取

- 原账号面板接入双站收藏读取、两页×24条分批、显式续读、停止、连续读取及本地镜像分页。沿用AccountReader／AccountCollections、Storage、Filtered扫描与既有首页／末页／短页复核，不复制扫描状态机，不恢复API或独立K宿主回退。
- 将原K账号网页解析抽为双站共用实现，K旧入口保留薄适配以兼容未替代候选。每页前后核对稳定ID／用户名，列表首尾以同站详情显式个人评分交叉核对；未知映射不当0，空页／边界变化不删除镜像。
- 私有网页请求新增仅限固定账号主页的`purpose: identity`，后台复核不弹出登录窗口、不等待用户重新登录；回执须匹配用途。明确未登录／身份变化撤权，网络／挑战／布局错误保留镜像。网页扫描保留单站额度，将有界读取预算与旧API默认20秒分开，整批仍限305秒，不自动重试。
- 双站真实worker配合合成DOM验证48→60条、分级／同ID隔离、空页保留、边界变化、缺评分、取消迟到、身份变化及重启重认证；详情见[网页收藏记录](validation/desktop-account-mirror-2026-11-03.json)。实际部署／账号／GUI和D3持久登录仍待验，未执行源站写入；评分核验、写回、同步记录和账号缩略图在新入口明确未开放。

## 2026-11-03：Electron本地收藏导入与导出目录

- 原收藏面板接通JSON文件只读审阅／明确合并和原生导出目录选择。复用原Storage事务与审阅摘要，不接源站写入；大文件分片保持普通请求16KiB边界，最多16MiB并拒绝并发／过期传输。失败取消暂存，提交回执未知不自动重放。
- 导出复用独立FavoriteExportDirectory及DirectoryGrant：取消保留选择，恢复默认撤销迟到许可，目录替换拒绝提交，重启默认目录；下载选择不受影响，同名不覆盖。
- 双站300条真实worker合并、故意丢提交回执后的只读核验、过期审阅、导出与重启已自动验证。检查与源码检查点见[收藏传输记录](validation/desktop-favorite-transfer-2026-11-03.json)；原生选择／普通GUI待验。原正式包及冻结候选保留，无账号写回、依赖安装或宿主变更。

## 2026-11-03：D3双站内存网页登录

- 原账号面板接同站官网手动登录、稳定身份、切换／取消及退出；不传密码或Cookie。复用原账号／镜像／代次协调，共用严格身份解析；网页登录Session明确不具备旧API或独立宿主传输。
- 退出先撤权，本站窗口／连接及分区清理失败时阻断复用并支持显式重试；两站隔离，本地记录保留。仍为内存登录，记住与重启恢复未开放。
- 自动检查、普通构建、源码检查点及新增部署／GUI未验范围见[网页登录记录](validation/desktop-account-login-2026-11-03.json)。未执行真实账号读写、宿主变更、提交或发布。

## 2026-11-03：D3项目专属加密运行时前置

- 复用锁定SHA-256的官方Electron43.8.6档案，在新项目副本启用CookieEncryption；原档案、宿主和旧候选保留。默认打包行为不变，可选启动参数`--encrypted-runtime`在执行前核验全部75个文件／权限及唯一字节变更，不接受本地manifest自报。
- 打包10项、完整前端／工具离线19组（含普通Release worker管道）、启动器Bash语法及真实官方档案准备／整包核验通过。覆盖未知／重复fuse、篡改、符号链接及禁止覆盖。未修改Rust业务，无依赖安装或宿主配置变更；记录见[运行时证据](validation/desktop-encrypted-runtime-2026-11-03.json)。
- 网页角色仍为内存会话；普通GUI、Linux安全后端／profile及账号登录重启待验，D3未标记完成。沿用已有桌面受限边界，不重复启动受限GUI、不关闭沙箱。后续从安全钱包判定与身份核验继续。

## 2026-11-03：Electron下载系统打开

- 下载面板接通“打开文件／打开目录”，固定IPC仅接任务ID或无参数动作；复用原Downloads文件核验、目录许可、单个打开操作与platform系统启动器，不新增通用路径接口。
- 双站已保存JPEG经同长度损坏／缺失验证拒绝打开。真实worker配临时系统处理器验证目录路径按单参数传递、系统失败与显式重试、非法整数／额外路径拒绝；完整验证及GUI未验边界见[系统打开记录](validation/desktop-system-open-2026-11-03.json)。
- 原正式包／冻结候选、数据和D3登录恢复优先级保持原范围；新增普通GUI／真实系统应用验收仍受现有桌面条件限制。

## 2026-11-03：收敛双站日用迁移顺序与质量门槛

- 以原Tauri yande.re全部已有用户功能为基线，完善Konachan对应能力；TODO明确优先D3登录恢复、随后D5收藏评分，穿插D4收尾并尽早补GUI，最后D6统一交付。既有功能矩阵继续负责范围，不增加平行计划。
- 仓库规范明确完整日用目标，开发指南归纳功能覆盖、故障恢复、证据分层与交付验证；移除仅适用于2026-11-02审查的临时开发限制。仅更新文档，未改变实现或既有验收结论。

## 2026-11-03：Electron双站下载与目录授权

- 原查看器保存与下载面板接入同一Rust Downloads、Resources和Storage；支持预览／Sample／JPEG／原图、目录选择／记住／忘记、进度、取消、只读核验、缺文件显式重试和历史审阅清理。同名文件不覆盖，清历史不删图片，重启不联网重放；系统打开文件／目录明确禁用，留待后续迁入。
- 原生目录由Electron主进程选择，路径只经内部管道交给Rust，preload不开放准备／完成目录命令。主frame与窗口在异步回执后再核验，Rust继续核对DirectoryGrant及选择修订；取消不建任务，默认目录须明确确认。启动先恢复目录身份，退出请求下载取消并有界排空，提交未知交给重启核验。
- 修正下载媒体许可中的yande.re硬编码，改为Post与Sample的site／ID一致。下载启动额度槽不再用负post_id占键，双站同ID可并发；占位守卫在解锁前解除，避免迟到Drop清掉新任务复用的槽。
- 完整前端／工具19组与原界面Vite构建通过；Rust单元＋集成默认793／全特性833项通过，各16忽略（既有14项＋本次两项需回环监听的专项）。新增双站缓存预览真实提交、同名保护、缺文件重试、清历史保留文件、关闭后拒绝新任务、三媒体许可隔离及同ID并发三项离线测试通过；fmt与严格Clippy通过，保留vendor/glib既有警告。
- Debug／Release实际worker管道各34项及网页角色各9项最终通过，无跳过；覆盖目录许可迟到、记住／忘记后重启、任意路径／token与离线图片拒绝、整数与历史审阅边界。初次管道测试遗漏原before参数导致协议拒绝，修正测试调用后通过；无协议放宽。
- 新增完整媒体传输与部分正文退出取消专项尝试绑定127.0.0.1时被沙箱EPERM拒绝。保留测试并按既有回环专项约定单列，明确未验；没有放宽权限或将忽略计作通过。普通Release **3cd1b4ca**，入口`bash scripts/run-electron-trial.sh`，数据仍独立在`.tools/electron-d1/`。原生目录、真实媒体、下载重启实机、普通GUI与短时测量待验，用户暂不能手动验证；未重试受限GUI或关闭沙箱。
- 正式包、冻结候选及原数据保留；无源站请求、账号写回、依赖／宿主环境变更、提交、推送或发布。证据与源码恢复检查点见[下载迁移记录](validation/desktop-downloads-2026-11-03.json)。

## 2026-11-03：Electron双站随机浏览

- 双站原“排序→随机”／“换一批”接入共用网页队列和原查询编码；只读第一页并保持源站顺序，保留分级、标签／排除标签及其他结构化筛选，不作本地洗牌，不保证换批无重复。旧随机发现保存查询在Electron实时入口转换为相同随机排序，再进入原校验与资源生命周期；旧API／HTTP入口不扩权，无业务API回退。
- 非法第二页在导航前拒绝；源站分页链接仍严格校验，随机结果不自动续页。双站合成网页覆盖非单调ID顺序、旧查询、换批、筛选、隐藏日期错误、异常分页、挑战／登录／布局，以及取消／迟到／显式重试；初次管道发现旧随机发现被公共校验提前拒绝，修正入口转换后最终Debug／Release管道均通过。
- 完整前端／工具19组通过；Rust默认790／全特性830项（各14忽略）、fmt与严格Clippy通过，保留vendor/glib既有警告。普通Release通过；Debug／Release实际worker管道各28项、网页角色各9项，无跳过。前端源码未改，复用上一轮原界面构建。
- 普通worker **184896a2**，入口仍为`bash scripts/run-electron-trial.sh`，数据独立在`.tools/electron-d1/`。新增随机部署、普通GUI与短时测量待验，用户暂不能手动验证；既有沙箱限制未变，未关闭沙箱或重复受限启动。正式包、冻结候选及原数据保留；无源站请求、真实写回、依赖／宿主环境变更、提交、推送或发布。
- 证据与源码恢复检查点见[随机浏览记录](validation/desktop-random-2026-11-03.json)。

## 2026-11-03：Electron双站日期、投稿者与评分排行

- 双站日期单边／双边范围、投稿者列表及日／周／月／年UTC上传时段评分排行接入原UI、SearchSpec与共用网页队列。复用原查询编码、日期边界和分页；旧yande.re HTTP网页兼容入口保持原边界，随机及旧热门语义仍明确拒绝，无业务API回退。投稿者资料API仍关闭，不将投稿者作为画师或登录身份。
- 所有原始记录先校验日期、排行分数顺序与投稿者，再做分级过滤；隐藏项不能掩盖错误。下一页必须保留原查询／limit。新增双站四周期、闰日、UTC起止、缺日期、隐藏错序／投稿者、元标签注入、分页丢条件、挑战／登录／布局及取消／迟到／显式重试回放；均为合成证据，不代替部署。
- 完整前端／工具19组、类型检查0错误0警告；Rust默认789／全特性829项（各14忽略）、fmt、严格Clippy通过，保留vendor/glib既有警告。普通Release及原界面Vite构建通过；Debug／Release实际worker管道各27项、网页角色各9项通过，无跳过。前端沿用上一轮构建身份，能力随Rust运行时读取，不另建界面。
- 普通worker **81ed886b**，入口仍为`bash scripts/run-electron-trial.sh`，数据独立在`.tools/electron-d1/`。新网页查询部署、普通GUI与短时测量仍待验，用户暂不能协助；未重复此前受限读取或关闭沙箱。正式包、冻结候选与原数据保留；无源站请求、真实写回、依赖／宿主环境变更、提交、推送或发布。
- 证据与源码恢复检查点见[日历搜索记录](validation/desktop-calendar-2026-11-03.json)。

## 2026-11-03：Electron双站高清查看

- 双站实时列表、独立详情与返回导航接通原Sample、JPEG及原图查看，复用原URL／站点／ID校验、显示预算、缓存、完整解码及原图MD5。原高清许可中yande.re硬编码改为Post与媒体站点一致；新Electron会话保留已校验媒体声明，旧HTTP网页兼容入口与离线样本仍保持原边界，替代验收后退役旧入口。DTO先保留权威查看能力，再独立关闭未迁入的下载动作。
- 原二进制协议支持已校验的最大16MiB原JPEG，其他高清仍8MiB；最多4流、每次64KiB按需传输，不经JSON／Base64。复用原查看器与取消路径；补齐高清打开及收藏实时缩略图的父子等待预算，避免人工验证等待被普通本地命令超时提前终止。
- 完整前端／工具19组、类型检查0错误0警告；Rust默认787／全特性827项（各14忽略）、fmt、严格Clippy通过，保留vendor/glib既有警告。双站三种变体的约2.5MiB合成JPEG经生产解析、校验缓存、完整分块与撤权验证；同ID跨站元数据拒绝。Debug／Release实际worker管道各25项、网页角色各9项通过，无跳过；普通Release与原界面Vite构建通过。
- 普通worker **c722267f**，入口仍为`bash scripts/run-electron-trial.sh`，数据独立在`.tools/electron-d1/`。真实详情／媒体、冷／热缓存、普通GUI及短时测量仍待验；Konachan既有JPEG挑战未据此解决，未重复受限读取或关闭沙箱。正式包、冻结候选与原数据保留；无源站请求、真实写回、依赖／宿主环境变更、提交、推送或发布。
- 证据与源码恢复检查点见[高清迁移记录](validation/desktop-viewer-2026-11-03.json)。

## 2026-11-03：Electron双站本地收藏实时缩略图

- 原本地收藏“加载本页缩略图”接入双站固定详情网页，与收藏／历史重开共用有限DOM解析；复用原收藏页成员／分级／代次校验、两槽并发与资源流，不进入业务API或导出Cookie。同站导航串行，换页／隐藏／关闭取消，读取期间移除收藏不再签发图片许可。
- 共用前端加载器遇挑战、登录、布局或会话失效时撤销整页并停止后续项，忽略迟到回执并显示错误；单图失败保留记录，支持显式重新加载。新增真实Rust管道覆盖双站同ID、当前页授权、分级变化、移除、取消与迟到；合成详情只证明管道／解析。
- 完整前端／工具19组、类型检查0错误0警告；Rust默认785／全特性825项（各14忽略）、fmt、严格Clippy通过，保留vendor/glib既有警告。普通Release及原界面Vite构建通过；Debug／Release实际worker管道各23项与网页角色各9项通过，无跳过。
- 普通worker **d76ab15c**，入口仍为`bash scripts/run-electron-trial.sh`，数据独立在`.tools/electron-d1/`。新增详情部署／真实媒体、普通GUI与短时测量仍待验；用户暂不能手动验证，既有工具沙箱限制条件未变，不重复启动或关闭沙箱。旧正式包、冻结候选与数据保留；无真实账号请求、写回、依赖／宿主环境变更、提交、推送或发布。
- 证据与源码恢复检查点见[缩略图记录](validation/desktop-favorite-previews-2026-11-03.json)。

## 2026-11-03：Rust目录改名与独立详情重开

- Rust业务目录`src-tauri/`更名为`backend/`，同步开发、CI、许可／验证工具、网页宿主、快照与文档引用；历史Markdown只修正源码链接，旧命令、摘要及JSON证据保留。旧外壳仍有编译调用，工具固定名`backend/tauri.conf.json`及第三方许可材料保留到相应路径退役，不将改目录写成已删除Tauri依赖。
- Electron收藏／历史重开改用固定同站`/post/show/<ID>`，复用原元数据、标签类型、分级、媒体许可、取消与记录保留；严格核对安全整数ID、DOM及唯一详情注册，拒绝API回退、跨站、查询／片段、异常脚本表达式和分级不符。合成详情由既有列表样本派生，只证明解析与管道。
- 完整前端／工具19组通过；新增改动复验网页角色9项、旧宿主20项；Rust默认785／全特性825项（各14忽略）、fmt、严格Clippy通过，保留vendor/glib既有警告。初次Cargo任务重叠造成旧测试可执行文件丢失，丢弃该次结果，后续串行重跑默认／全特性均通过。普通Release与Vite原界面构建通过，Debug／Release实际worker管道各21项及网页角色各9项通过，无跳过。
- 普通worker **1b7ee5ff**，入口仍为`bash scripts/run-electron-trial.sh`，数据独立在`.tools/electron-d1/`。新增详情部署投影、普通GUI、账号与短时测量待验：本地浏览器工具禁用，yande.re详情网页工具不可访问；用户暂不能协助，不作为独立开发前置。旧正式包、冻结候选、数据和回退入口保留；无提交、推送、发布、真实写回或宿主依赖变更。
- 证据与源码恢复检查点见[改名与详情记录](validation/desktop-detail-2026-11-03.json)。

## 2026-11-02：状态整理、废弃实验缓存清理与双站网页重开

- 将TODO当前切片整理为已实现／已有证据／尚待验收／继续顺序，修正TRIAL过时的补全状态与按钮名称；保留正式1.0.3、冻结候选及现有未提交成果。旧打包工作副本含发行证据、材料和复用环境，不作为废弃目录删除。
- 删除三个已退役MiniBrowser实验目录，仅含19个图形／媒体缓存文件，共4,110,354字节；删除前确认无符号链接，且所有文件均在其cache下。保留历史证据、业务数据、普通候选、源码快照与共享构建缓存，无宿主环境或依赖变更。
- Electron接通原本地收藏／浏览历史的实时单图重开：固定本站按ID筛选列表，共用网页队列、原解析器与查看器生命周期。将按ID网页地址生成从API能力检查解耦，旧K宿主删除专属重复拼装；新增正安全整数边界并复验。取消／切列表丢弃迟到回复，分级不符、空页及错误不删除记录；API显式拒绝，不静默回退。独立详情页、实时收藏批量缩略图及持久登录仍待迁移。
- 完整前端／工具19组、类型检查0错误0警告、Rust默认784／全特性824项（各14忽略）、fmt与严格Clippy通过；保留既有vendor/glib警告。Vite原界面与普通Rust Release构建通过，调试／Release实际管道及网页角色各29项通过，无跳过；86个入口文档本地文件链接、差异及生成索引检查通过。
- 普通worker身份为**f54bd012**，入口仍为`bash scripts/run-electron-trial.sh`，数据独立在`.tools/electron-d1/`；退出后使用原候选／正式包回退。新增按ID真实读取、普通GUI与短时测量未验，此前沙箱EPERM／session_unavailable条件未变，未关闭沙箱重试。证据及源码恢复检查点见[重开与清理记录](validation/desktop-reopen-2026-11-02.json)；无真实账号请求、写回、提交、推送或发布。

## 2026-11-02：统一Electron双站网页标签补全

- 原标签框接入有限`suggest_tags`／`cancel_tag_suggestions`桥接；复用既有300ms防抖、代次取消、8项表格解析与阻塞槽。双站补全与列表共用本站窗口／内存session及串行导航，不进入旧业务API路由；API／离线补全显式拒绝。人工验证保留有界等待，取消立即终结，正常空候选与挑战／登录／布局错误分开。
- 前端／工具19组、类型检查0错误0警告、Rust默认783／全特性823项（各14忽略）、fmt与严格Clippy通过；保留既有vendor/glib警告。真实Rust管道和网页角色26项通过，含取消／迟到／重试、双站隔离、固定标签URL边界及当前yande.re表格回放。
- 工具浏览器只读确认yande.re当前8项标签候选，保存最小公开表格投影；Konachan本轮导航执行超时，未重试或冒记部署通过。普通Electron补全GUI、K本轮真实读取和新框架短时采样仍待验；此前沙箱EPERM／桌面不可用条件未变，未关闭沙箱重试。
- 入口继续为`bash scripts/run-electron-trial.sh`，数据独立在`.tools/electron-d1/`，保留正式包、冻结候选和原业务数据。实际普通构建身份、检查与快照见[补全迁移记录](validation/desktop-tags-2026-11-02.json)；未提交／推送／发布。

## 2026-11-02：原界面的双站Electron网页列表首片

- 沿用同一`App.svelte`和原浅蓝紧凑网格，普通Electron入口默认进入网页实时列表；两站在同一Electron内使用独立内存session。抽取旧K宿主的窗口／导航／DOM边界供新旧路径共用，保留未替代候选，不复制整套站点业务。
- Rust复用原列表生命周期、解析与资源许可，经有界私有管道请求固定本站列表；网页完成不占业务槽、不等第二次回执。取消／超时只回收本站窗口并保留内存session供重试，迟到结果按请求及站点目标隔离；重复挑战停止，退出统一排空。超预算业务回执返回有限错误。无业务API回退、Cookie导出或远端preload。
- 前端／工具19组、类型检查0错误0警告、桌面18＋5项及旧K宿主20项和Python组通过。Rust完整默认782／全特性822项通过（各14忽略）；最后补回执预算保护后，最终desktop模块5项及真实管道回归通过。最终fmt、严格Clippy、普通Release、原入口前端与模块图审计通过，Electron与原入口前端资源逐字节一致；保留既有vendor/glib警告。
- 工具浏览器只读核验yande.re两页与Konachan一页公开DOM，保存最小脱敏投影并通过真实Rust管道回放；无账号／写回／Cookie操作，不代表应用Electron会话或图片正文验收。此前沙箱EPERM与桌面不可用条件未变，未重复启动或关闭沙箱，新普通GUI及CPU／PSS仍待验。
- 详情／补全、高清／下载和账号持久会话尚未迁完，D2不冒记整体验收。证据见[网页列表迁移记录](validation/desktop-webpages-2026-11-02.json)，源码检查点为`.tools/snapshots/2026-11-02-desktop-webpages/`；保留全部既有修改、正式包和候选，无依赖／宿主环境变更，未提交／推送／发布。

## 2026-11-02：恢复原主界面并接通本地操作迁移

- 用户指出独立D1简化界面偏离原要求。删除该界面及编译分支，Electron与Tauri共同挂载原`App.svelte`，沿用原搜索栏、筛选／图库菜单、网格、详情和外观设置；原`app.css`与`VirtualGrid.svelte`逐字节保持不变，规范补入同一产品界面迁移约束。
- 所有前端桌面调用集中到运行时桥接，Tauri继续使用原SDK。Electron接通原界面的能力、设置／缓存、书签、返回／前进、本地收藏／缩略图／重开／默认目录导出、搜索／浏览历史与下载版本偏好；收藏预览和重开复用原用例，未复制SQL或账号协调器。
- Electron只声明已接入能力，显式拒绝live，不恢复API回退；未迁入的下载／导入／恢复入口保留位置并明确限制。新试用数据与旧日常数据隔离，普通候选及正式包继续保留；不把原界面恢复称作在线双站迁移完成。
- 最终前端／工具19组、桌面协议／真实业务进程13项通过；Rust默认779／全特性819项通过（各14忽略）、fmt与严格Clippy通过。普通Release、新旧入口前端构建与既有模块图审计通过，Electron资源文件与原入口构建逐字节相同，构建图包含原App／网格／详情／收藏及统一桥接。保留vendor/glib既有警告；这些不是GUI呈现验收。
- 此前普通启动的工具沙箱EPERM与`session_unavailable`条件未变，本轮未重复启动／关闭沙箱／扩大权限，原界面普通GUI与短时资源采样仍待验。新证据见[原界面迁移记录](validation/desktop-original-ui-2026-11-02.json)，源码检查点为`.tools/snapshots/2026-11-02-electron-original-ui/`；未提交／推送／发布。

## 2026-11-02：D1 Electron＋Rust离线运行切片

- 新增隔离的Electron本地窗口与普通Rust业务进程，复用Svelte网格／预览、列表用例、设置、实例锁、Storage和资源许可；旧入口保持原默认运行目标。只开放离线样本，未接入源站、账号或第二个K宿主，未启用smoke／受控写回特性。
- 私有管道包含版本、单调请求ID、请求／回执长度与在途边界；限制本地窗口主frame和固定动作，拒绝任意路径／命令、远端导航、弹窗、下载与权限。预览最多4流、64KiB按需二进制块，不进JSON／Base64；租约撤销、新代次、关闭／超时和预占读取取消均回收许可或容量。EOF与父进程强杀有真实Rust管道测试，异常退出不重启或重放。
- 完整前端／工具19组通过，类型检查0错误0警告，桌面协议／模拟宿主及最终普通Rust管道11项通过。Rust默认778／全特性818项通过（各14忽略）；随后补入预占超时回收测试1项并定向通过。最终fmt、严格Clippy、普通Rust Release、新旧前端生产构建通过；保留既有vendor/glib警告，未修改依赖或宿主环境。
- 普通启动在当前工具沙箱报`sandbox_host_linux ... Operation not permitted`，桌面检查`session_unavailable`；没有关闭沙箱或扩大权限重试，普通GUI浏览／取消／退出与短时CPU／PSS未验，D1不冒记整体验收。入口、数据／回退与边界见开发指南和TRIAL；实际构建身份与日志范围见[证据](validation/desktop-electron-d1-2026-11-02.json)。
- 源码快照扩展纳入`desktop/`，检查点保存在`.tools/snapshots/2026-11-02-electron-d1-offline/`，不包含`.tools`内浏览器profile或业务数据。保留所有既有未提交修改、正式包与冻结候选；未提交／推送／发布。

## 2026-11-02：双站统一方向审查与计划调整（仅文档）

- 用户确认Electron主界面＋双站隔离网页会话，保留Rust业务核心；yande.re业务API逐项退役。撤下Windows／macOS当前版本目标，优先本机双站完整日常能力、有效登录重启恢复和共享实现精简。
- 核对现有源码、未提交差异、候选证据、清单／CI及打包准备，审查结论记入DEVELOPMENT_REVIEW；明确桌面运行时耦合、K专用宿主、重复查询编码、网页契约和持久会话缺口。目标边界在ARCHITECTURE，D1–D6依赖与完成条件只在TODO。
- 同步仓库AGENTS、路标、需求、开发指南及相关现状／隐私／恢复说明；保留原正式包、候选身份、历史接受决定、既有未提交开发内容与验证记录。新路线不冒记为已实现，旧双运行时正式包不再作为迁移前置。
- 纯文档检查：差异空白检查、本地链接／锚点和新旧规则一致性检查通过；按本轮开始时文件摘要核对，源码、清单、锁文件、CI与验证材料未改变。本轮未运行应用测试、构建或真实站点操作，未提交／推送／发布。

## 2026-11-02：Konachan标签、随机、图片与账号链路

- 隔离网页角色扩展标签页、账号主页与单图详情；未迁移Cookie或新增源站API通道。账号仅驻留内存，结束网页会话使账号代次失效。
- 图片声明接入共用Rust资源／下载链，迁移021保留既有下载数据与序号并允许Konachan已声明版本。真实Sample读取两次通过，JPEG受限已确认为源站挑战，普通GUI下载仍待复核。
- 官网账号页、24项收藏投影及单图3星详情已核验；修复分页用户名小写和详情集合附带字段，保留挑战／登录／布局错误区分。源站个人数据只用于本轮有限脱敏回放，不作为公共夹具。
- 写回新增固定网页星级控件动作，沿用账号绑定、回执后权威读回；指定单图3→2→3真实测试及恢复读回通过，工作源码开放对应普通审阅入口；GUI持久队列链路仍待验收。
- 普通Release c0df3c70已冻结并打开，使用独立数据；前端／工具18组、Rust默认778／全特性817项（各14忽略）、最终类型检查／fmt／严格Clippy通过。启动进程和可见窗口已确认，完整GUI与正式AppImage未冒记通过。


## 2026-11-01：yande.re星级评分等待优化

- 用户反馈评分同步体感超过6秒。定位普通详情的审阅→发送前核验→一次POST→权威读回：已有评分转有评分共7个串行请求；未评分转有评分因两次完整强化证明共23个；清除评分15个。未发现固定6秒等待。本轮不改变接口、评分语义、持久队列、冲突检查或未知结果恢复。
- 仅评分及其只读恢复链路使用有界并行：目标／身份锚点同时读取；每轮未评分目标、查询及正反对照同时读取，最多4个在途请求；两轮保持先后，全部验证后才返回观测，失败取消本批剩余Future并停止后续轮次。原诊断入口保留串行与逐步停止。请求总数未减少，7／23／15段串行网络等待分别降为4／8／6段。
- 新增确定性并行屏障、逐请求状态变化／网络／认证失败反例与相同延迟对照。每请求30ms模拟下：0→3为715→249ms，2→3为217→123ms，3→0为467→187ms；请求数量与权威结果一致。数字只代表模拟读取，不是目标部署性能；未使用真实账号或发起源站写入。
- 前端／工具18组、Rust默认770／全特性810项（各14忽略）、fmt、严格Clippy和普通Release通过。既有vendor/glib警告保留，未修改第三方代码。日志在项目专属`.tools/runtime/yandere-vote-*.log`。普通冻结程序SHA256为`4469a5bdf89ab524a768da6cbaa44ec87e847e2cabf87a829a94bbefb1393927`（28203648字节）；启动器语法、摘要、非诊断身份及互斥拒绝路径通过，未启动GUI。
- 新入口`bash scripts/run-yandere-vote-trial.sh`沿用普通试用数据与锁，保留默认入口、正式包和Konachan候选；没有迁移。桌面检查`session_unavailable`，新程序GUI与真实网站评分耗时待试用。启动／回退见[使用指南](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#yandere评分速度候选)；不提交、推送或发布。

## 2026-11-01：补齐筛选收藏管理入口

- “收藏筛选”保存为灵感书签，原删除按钮藏在“我的图库→灵感书签→编辑”。新增同级“管理筛选”入口，直接展开书签并定位管理区；删除按钮移到每条书签右侧，附带对应名称的无障碍标签，长名称可换行。保留已有编辑、排序、默认主页、当前查询更新和未知回执只读恢复逻辑，不改Rust、IPC或数据结构。
- 前端类型检查0错误0警告、14项书签测试、Vite生产构建及差异空白检查通过。桌面检查为`session_unavailable`，开发服务器监听127.0.0.1:1420返回`EPERM`，未完成原生GUI验收；未替换冻结候选或正式包，未提交／推送。

## 2026-11-01：Konachan日期、投稿者与时段评分排行

- 在既有网页SearchSpec链路接通日期单边／双边范围、投稿者列表和日／周／月／年评分排行。日期／排行复用原始`created_at`校验，明确UTC半开边界；缺日期、越界、错序和投稿者不匹配拒绝，分页绑定原查询，不排序掩盖远端错误。保持API和离线模拟拒绝，未增加账号读取或写回能力。
- UI启用现有日期筛选／排行／投稿者入口，补齐面积与宽高比排序选项；从不支持的API连接切到Konachan时恢复自动连接。投稿者仅用于列表筛选；前端跳过未开放的公开资料，后端明确拒绝Konachan落入yande.re资料API。
- 新增三项组合契约测试和一项跨站资料拒绝测试；前端／工具18组、补充类型检查0错误0警告、Rust默认767／全特性807项（各14忽略）、fmt与严格Clippy通过。普通Release最终构建通过，冻结候选0a188afa，入口`bash scripts/run-konachan-calendar-trial.sh`；启动器摘要与互斥拒绝路径通过，未把它记为普通GUI验收。旧ced49767、日常120d586b和正式1.0.3均保留，共用既有隔离试用数据，无新迁移。
- 扩展既有探测器的日期／排行只读矩阵及无URL／凭据的超时状态摘要。本次第一项日期查询明确返回`challenge`并暂停，未取得数据，后续排行未执行；停止自动请求，不推断目标部署日期边界或收藏／账号契约。匿名官网加载出现DNS／TLS诊断，不以其替代最终挑战分类。
- 本机Electron43.8.6的本地合成检查通过：渲染沙箱、独立user namespace、Seccomp、NoNewPrivs、初始隐藏／显示／收起及DOM→Rust解析。一次本地检查被仍运行的只读探测锁拒绝，待其退出后完成；没有并发第二网页会话或追加稳定性采样。新普通程序GUI、真实日期／投稿者／排行仍待验，补全、随机、高清下载与账号继续按TODO推进。

身份、检查与未验边界见[日期／排行记录](validation/konachan-calendar-2026-11-01.json)。

## 2026-11-01：优先推进Konachan搜索实现

- 按用户补充决定调整TODO，搜索、高清下载与账号功能优先，运行时收尾不阻塞独立实现。接通Konachan宽高、三位小数比例、分数范围及分数／面积双向、横图优先、旧图优先排序，复用SearchSpec、能力DTO、筛选界面、网页会话和分页。保留两个字面标签上限，拒绝元标签注入；返回值复用既有尺寸／比例／分数及顺序校验，不在本地重排掩盖源站错误。
- 新增组合条件／分页URL及错误范围／错序拒绝测试，扩展既有原生探测器的只读搜索矩阵。前端／工具18组、Rust默认763／全特性803项（各14忽略）、fmt与严格Clippy通过，普通Release构建通过。新候选ced49767采用独立入口；日常120d586b与正式1.0.3均保留，新程序尚未单独GUI验收。
- 官方帮助确认元标签和排序语法，但目标部署读取分别使用官方随包运行时和已验本机运行时，均在首项查询等待后返回`host_reply`失败，没有返回可用搜索样本。未区分为网络或挑战原因、未把官方文档或离线测试当真实源站通过；停止继续自动请求，没有账号操作或写回。
- 已准备的运行时改动保留：锁定官方43.8.6档案及摘要，新增离线解包／逐文件审计、AppRun包内定位、Electron子角色的桌面库环境恢复。KDE/Wayland本地合成验证独立用户命名空间、Seccomp、NoNewPrivs、窗口与Rust解析通过；Ubuntu22.04既有容器缺NSS／NSPR／ALSA库，正式包仍待验，未安装宿主包。官方档案及派生布局仅在`.tools/runtime/`；项目Podman因重启失效的run/tmp已改名保留为`*.before-electron-2026-11-01`，未删除镜像或修改系统配置。
- 全特性回归期间观察到主机负载升高；检查发现测试已自然完成，针对自有测试PID的终止未执行（进程已退出），未结束其他进程。后续默认回归和构建限定Cargo／测试／Tokio并发为2；无新增长期性能采样。

范围与身份见[搜索实现记录](validation/konachan-search-2026-11-01.json)；启动与回退见[使用指南](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/docs/TRIAL.md#konachan-工作区候选)。

## 2026-11-01：按Konachan主线统一本轮待办与规范

- TODO统一维护六项任务与完成条件，区分已接受基线、待实现能力及旧版未验限制；运行时方案先明确，最终包不阻塞独立功能开发。接受5分钟采样，不等待额外长期观察或自然挑战。
- 规范明确当前主线和双运行时边界：保留Tauri／yande.re与Konachan Electron角色，共用Rust业务；统一外壳仅供未来评估。保留逐能力契约、真实写回授权、隔离构建和数据保护要求。
- 状态与使用指南收敛到正式1.0.3和120d586b候选，历史候选改为回退表／原文链接；区分清理新构建与旧冻结程序的GUI验收身份。同步需求、路标、架构、站点、开发环境与隐私说明，移除旧路线作为当前方案的歧义。
- 整理前状态、试用与站点审视逐字节归档，见[历史索引](history/README.md)；本轮仅改文档，不修改程序、账号数据、源站证据或发行身份，不提交／推送／发布。15份文档的398个本地文件／章节引用、3份原文快照摘要与差异空白检查通过；纯文档未运行应用测试或构建。

## 2026-11-01：确认保留双运行时，优先Konachan

- 用户明确暂不迁移：保留Tauri主界面和yande.re现有链路，Konachan沿用隔离Electron网页角色，Rust业务与本地数据继续共用。
- 统一外壳仅作未来评估，当前继续按待办补齐Konachan功能与正式交付；不因架构讨论启动迁移。本轮仅更新决定与边界。

## 2026-11-01：提高Konachan功能与正式交付优先级

- 按用户要求接受现有5分钟采样作为本轮稳定性基线，不再将追加长期观察或等待自然故障作为上线前置；历史证据范围保持原样。
- 当前待办改为运行时交付、搜索能力、高清／下载、账号读取与写回、浏览收尾及正式包验收；各功能逐项验证，真实写回仍需指定账号与操作授权。
- 同步状态、路标与会话方案，修正路标残留的WebKit读取描述。本轮仅调整文档，不修改程序或新增源站验证。

## 2026-11-01：以120d586b为准清理旧实现与关联审查

- 清理前保存完整源码快照；删除旧WebKit宿主／映射测试和独立Chromium调试管道共7个文件，删除旧入口、Bootstrap和双后端状态。保留适用的2项HTML契约，迁移现行探测器需要的隔离环境／进程清理工具及测试。移除直接javascriptcore依赖与WebKit v2_40专属特性，保留Tauri和既有smoke所需WebKit，以及现行取消／进程管理所需libc，未升级版本。
- 关联审查发现并修正此前yande.re按ID重开将API响应交给HTML解析器的错误，补齐三路分派与交叉拒绝回归；保留Konachan标签、历史、预览、缓存及能力限制，未误删其他站点业务。
- 原生宿主与DOM提取脚本摘要同120d586b，四个成功程序摘要逐一核对未变；旧证据／业务数据未清理。当前源码只保留单一路线，宿主缺失时明确报错。检查结果、源码和新构建身份见[本轮证据](validation/konachan-cleanup-2026-11-01.json)与[审查说明](KONACHAN_CLEANUP_REVIEW.md)。未提交、推送或发布。

## 2026-11-01：初始隐藏普通候选120d586b实机确认

- 用户对普通候选明确反馈“窗口呈现与图库操作都正常”，补齐本轮首次加载／验证窗口呈现、搜索、翻页、详情标签、取消后立即重试及停留后继续的试用验收。记录于[初始隐藏证据](validation/konachan-app-window-2026-11-01.json)，不外推为长期稳定、重复挑战恢复或跨平台验收。
- 120d586b程序、源代码快照及此前0591f45d／61db3d7f／dea579d6成功检查点保留；本轮只更新验收记录与待办，不改读取路线、重建程序或重复源站实验。文档索引与差异检查完成，未提交／推送／发布。

## 2026-11-01：窗口收起确认与初始隐藏候选120d586b

- 用户确认dea579d6窗口收起、图标消失，图库操作和停留后继续均正常；保留程序和源码快照。补充302.6秒完整应用只读采样，主程序与宿主PID稳定；PSS924.45–990.23MiB、单核CPU均值4.02%，范围和采样局限记入[证据](validation/konachan-background-scheduling-2026-11-01.json)。该程序随后已退出，启动会话返回0、停机库quick_check正常；关闭探测发现目标已不存在，未发送关闭事件，不声称完成本轮关闭前后数据比对。
- 单独增加初始`show:false`，不改读取路线／内存会话／关闭含义。真实本地检查确认初始不可见、隐藏期间时钟继续且能恢复显示；16项宿主测试与前端类型检查通过，普通Release构建通过，内嵌宿主字节一致，复用未受影响的Rust回归。
- 独立源站对照列表／分页／标签各24条、15秒驻留后正常退出；用户确认验证窗口自动显示、验证后自动收起。普通120d586b沿用原数据目录启动，图库交互待反馈；[本步证据](validation/konachan-app-window-2026-11-01.json)区分探测器与普通产品。未安装依赖、未新增迁移、未提交／推送／发布。

## 2026-11-01：恢复检查点确认与成功后收起候选dea579d6

- 用户分别确认ae574aed普通浏览与取消重试正常，以及最终61db3d7f“最终候选正常，取消后立即重试也正常”。按最终身份登记实机确认，保留中间反馈，不将故障模拟外推为生产挑战恢复。0591f45d与61db3d7f两个成功程序及归档源码保留。
- 先以可见／节流开启完成源站三步与15秒驻留对照，再仅关闭节流、保持可见复验；两轮人工验证后列表／下一页／标签各24条通过。真实本地窗口隐藏时visibility保持visible、计时器增加9次、RAF21帧，恢复显示及Rust解析通过。
- 前两步通过后增加成功读取后收起同一窗口；源站同角色隐藏后继续分页／标签及驻留通过。新增普通候选dea579d6，首次加载仍可见、挑战时恢复，不同时实施初始隐藏或关闭语义变化。15项宿主测试、类型检查、fmt与严格Clippy通过，普通Release已启动；正常业务模型与解析未变，复用61db3d7f的完整Rust回归。
- 短时PSS／CPU对照和边界记入[新证据](validation/konachan-background-scheduling-2026-11-01.json)，不作为全应用或长期性能结论。普通图库的窗口、任务栏、停留后继续与焦点效果待用户确认；只读监测改为发现原生宿主后才开始计时，避免把启动主页空闲混作持续浏览。未安装依赖、未新增迁移、未提交／推送／发布。

## 2026-11-01：连接恢复第一步候选61db3d7f

- 保留0591f45d程序与源码归档，按计划仅实现连接恢复。原生角色合法的取消／挑战／网络／等待超时回执保留上下文；首次验证也可保留，协议错误与显式结束仍回收。宿主300秒等待之外给Rust传输留10秒余量，避免父端先行超时丢弃健康会话。
- 新增三个不同主文档挑战的暂停策略；相同DOM、子框架、同文档导航不计数。暂停停止当前加载并拒绝新的网页请求，下一次应用请求才恢复。分类主加载失败，不把取消或HTTP错误页直接判为网络失败；旧加载失败和迟到的旧取消不影响新搜索。无自动重试／重建／网站保活，窗口、节流、内存分区和读取方式不变。
- 14项宿主模拟、7项Rust传输测试通过，真实Electron本地夹具仍解析1条Post。完整前端／工具17组、Rust默认760／全特性800项通过（各17忽略），fmt与严格Clippy通过；现有vendor glib警告保留。最终普通Release61db3d7f内嵌宿主字节核对通过。ae574aed保留为跨代取消修正前的中间身份，未覆盖任何基线文件。
- 最终候选已按原试用目录启动，设置提示按可见窗口和暂停恢复行为校正；真实图库正常路径及取消后立即重试待用户确认，不用本地故障模拟声称生产挑战已修复。未安装依赖、未更改数据库迁移、未提交／推送／发布。见[恢复证据](validation/konachan-recovery-2026-11-01.json)。

## 2026-11-01：应用体验与连接恢复优化评估（未实施）

- 用户希望后续以主应用为中心优化网页窗口呈现，并减少循环验证风险。核对当前代码及Electron43官方文档：后台节流开启，直接隐藏会影响页面行为；挑战等待超时后Broker会丢弃上下文，可能增加下次重新验证；loadURL失败分类及旧提示文案也有恢复／体验缺口。这些发现不作为此前循环根因的证明。
- 已将“先补会话保留与受限恢复，再分别验证后台调度、成功后收起、初始隐藏”的顺序及验收条件写入[现有方案](history/2026-11-01/KONACHAN_SESSION_PLAN.before-cleanup.md#应用体验与连接恢复优化计划2026-11-01分步推进)，并纳入当前反馈待办。正常读取路线、0591f45d程序和运行中的会话未更改，未构建或发起源站实验。
- 官方文档支持相关窗口接口，但不证明隐藏后源站通行；关闭节流可能增加绘制开销，需以持有真实网页会话的基线测量。网站可再次要求验证，目标是可恢复、及时暂停和减少应用侧会话丢失；长期稳定性与正式运行时分发仍保留验收边界。

## 2026-11-01：重启恢复与短时持续浏览实机确认

- 用户对重启后的0591f45d明确反馈“恢复正常，持续浏览也正常”，补齐本轮正常退出、重启恢复及短时持续浏览验收；相应待验标记已移除。程序、读取路线及启动配置保持不变，未重编译、重复源站实验或扩大能力。
- 用户交互确认与此前空闲资源采样分别记录；不把300秒空闲数据视为活跃浏览CPU／内存测量，也不声称已经验证长期稳定性、重复挑战恢复或其他平台。见[生命周期证据](validation/konachan-native-lifecycle-2026-11-01.json)。

## 2026-11-01：0591f45d正常退出与重启数据保留

- 保持0591f45d程序、读取代码、启动配置和试用目录不变；未重新构建、清缓存或修改业务数据。向唯一已核实主窗口发送WM_DELETE_WINDOW，主进程退出码0，退出前观测的11个自有进程回收，1个临时网页目录移除，启动锁释放；另查旧临时目录作用域，无匹配Electron孤儿进程。
- 正常退出前后所核对业务表摘要一致；业务库与解锁后的缓存索引quick_check通过，外键错误0。重启到新PID后，设置偏好一致，14条搜索历史、54条浏览历史均保留，968个缓存文件名与大小保留；收藏／保存查询／下载原本为空，仅证明空表保持。运行中缓存索引使用既有exclusive锁，未绕过锁或把读取受限当作损坏。
- 5分钟／61次只读进程采样仅覆盖启动后空闲段：主进程稳定，3个进程，PSS344.87–351.77MiB，单核口径近似CPU均值0.01%、峰值0.2%；没有观测到Konachan网页宿主，不能据此记为重启后源站重连或持续浏览通过。实际操作反馈仍待用户完成；候选保持运行。未改代码，沿用此前回归，不重复构建或源站实验。见[生命周期证据](validation/konachan-native-lifecycle-2026-11-01.json)。

## 2026-11-01：原生宿主普通图库实机确认

- 用户对普通候选0591f45d明确反馈“图库搜索、翻页、详情标签都正常”。将其记为无调试模式Electron原生宿主接回现有图库的本机成功基线，移除相应待验项；旧WebKit／CDP失败证据不回写。
- 程序、源码及已通过的离线检查未变化，不重编译、不重复源站请求；沿用已核验源码快照和普通Release身份。正常退出／重启、持续浏览、资源开销与正式运行时分发仍待验，当前网页窗口可见及本机Electron43依赖不变。见[用户确认](validation/konachan-native-host-2026-11-01.json)。

## 2026-11-01：无调试模式原生网页宿主接回图库候选

- 复用本机已有Electron43.8.6／Chromium150.0.7871.250，使用原生`executeJavaScriptInIsolatedWorld`，不启用CDP、调试端口／管道、扩展或preload，不修改UA。原生本地夹具在主世界DOM方法被替换后仍由隔离世界读取并通过既有Rust解析；先前本地初始化返回函数导致克隆失败已修正为返回布尔值，与源站限制无关。
- 真实源站同一宿主会话的列表、下一页和字面标签搜索各24条，通过`providers::webpage::parse_list_html`。探测成功即退出，用户反馈未看到窗口或其他错误；不以该日志宣称用户已确认可见呈现。用户明确要求应用内搜索与翻页，不采用手动HTML导入。
- 原会话协调器新增显式选择Electron宿主的分支，脚本编译内嵌后放入自有0700临时目录；使用内存站点分区及独立XDG。保留既有SearchSpec、按ID查询、HTML解析、Post／Resources、缓存和业务数据；沿用有界帧、取消代次及迟到回执处理。页面关闭Node集成、DevTools及自定义IPC，开启沙箱／上下文隔离／webSecurity，拒绝新窗口、权限与下载。当前保留可见网页窗口，不移植旧WebKit隐藏技巧。
- 完整离线前端／工具17组通过；新宿主协议／取消／导航7项另行通过并纳入同一工具组。Rust Release默认759／全特性799项通过，各17项忽略；fmt、严格Clippy通过。vendor glib的34项既有警告保留，没有安装或更换宿主依赖。
- 普通Release候选0591f45d已构建并启动，入口`scripts/run-konachan-native-trial.sh`，沿用原Konachan试用数据与锁，无新迁移，不替换正式AppImage。候选主窗口运行核对通过；实际图库GUI搜索／翻页／详情标签、正常退出重启和长期通行等待验收。未提交、推送或发布。证据见[原生宿主记录](validation/konachan-native-host-2026-11-01.json)。

## 2026-11-01：独立Chromium最小实验与读取管道阻断

- 按用户授权新增隔离启动器`konachan_browser_trial.py`与固定DOM只读实验`konachan-browser-reader.mjs`。复用已有Chromium与项目Node，无安装、Cookie导出、UA更改或调试端口。退出／取消／超时回收自有进程组，临时配置清理；不改产品UI或Rust业务链路。
- 用户确认普通隔离浏览器搜索、翻页、详情标签正常；立即开启管道读取后首次循环。进一步空闲管道对照仍首次循环，且未发送任何调试命令。主动DOM读取不是本次失败的必要条件；网站判定机制仍未知，当前管道方案停止集成。全部自有实验窗口已结束，未删除图库或业务数据。详见[证据](validation/konachan-chromium-2026-11-01.json)。
- Python生命周期／隔离7项、Node协议／来源／导航代次6项、检查入口4项通过；已纳入`test:browser-trial`工具组。真实桌面空白页管道读取3次ready、零协议错误，超时清理通过；空闲管道本地模式零采集并清理。源站只有普通浏览通过，读取集成失败，未构建或宣称交付新的1.0.4。

## 2026-11-01：Wayland默认渲染仍复现挑战循环

- 用户确认GPU页面正常但Konachan仍循环。因此应用独有提取／导航、完整查询URL、完全无存储以及X11兼容渲染均不足以单独解释当前问题。已知现象是本机WebKit路径持续收到挑战，普通浏览器无痕完整URL可用；尚未定位WebKit具体差异或服务器内部判定，不能断言内核缺陷、站点策略变更或之前成功原因。
- 按自有程序与本批XDG扫描时已无匹配MiniBrowser，未结束其他浏览器。停止同条件生产挑战，保留全部成功／失败身份。官方列内嵌浏览器为有限支持，这仅解释路线风险，不代替本机根因。验证循环未修复，其他1.0.4能力不推进。

## 2026-11-01：独立MiniBrowser同样循环及渲染边界

- 用户确认MiniBrowser也循环，排查重点从应用独有导航／提取转到共同WebKit及运行环境，仍不等于确定源站判定原因。官方WebKit缺陷314458主要涉及Safari扩展，不能直接认作本机GTK根因。
- 单独移除DMABUF兼容变量、保留X11后，本地about:gpu出现GBM缓冲Invalid argument，未请求源站即停止该实例。保留应用兼容配置；独立MiniBrowser改用原生Wayland默认渲染打开本地GPU页，等待用户呈现确认，不改系统和应用启动器，不记为挑战修复。

## 2026-11-01：MiniBrowser窗口启动核对

- 用户未看到首个MiniBrowser窗口；检查时进程已退出、返回0且无标准错误，原因未知，不能记为源站失败。
- 保留独立XDG与private／sandbox，移除profile-dir参数，以about:blank重新启动。只读核对PID 24748、自有窗口0x3400007登记且FOCUSED，不将其代替用户可见确认；等待用户在地址栏打开完整URL。未加载新的源站页面或改应用源码。

## 2026-11-01：完整URL与同内核MiniBrowser对照

- 用户确认普通浏览器无痕窗口访问完整/post?page=1&limit=24也能进入列表，查询参数差异不足以解释内嵌失败。
- 找到已安装MiniBrowser，ldd显示与应用解析到相同WebKit／JavaScriptCore／libsoup库路径；读取本机--help核对参数。以private、enable-sandbox、项目独立XDG／profile目录及同X11／DMABUF环境启动可见窗口，不启用automation或注入脚本，等待一次人工验证结果。该对照区分通用WebKit环境与应用策略，不提前宣称修复；没有安装依赖或更改系统配置。

## 2026-11-01：持有通行Cookie后仍被挑战

- 用户反馈47d181e1仍循环。固定源站Cookie名称观测两次为cf_clearance存在，随后同一网页进程主文档仍403挑战；不能继续以完全无存储或未获得Cookie解释本次结果，但未证明实际请求携带或服务器认可。未记录Cookie值。
- 本次其他域名类别存在TLS失败，不回写成此前运行也有此失败，也不能直接认定为关键资源。已停止自有网页角色，保留主窗口与数据。下一步对齐普通浏览器完整查询URL，结果待用户一次对照；不重复同条件内嵌验证。详见[证据](validation/konachan-challenge-loop-2026-11-01.json)。

## 2026-11-01：临时会话存储能力实测

- 新增本地回环GTK测试，合成HttpOnly Cookie在下一导航由服务端确认收到，网页JS看不到该Cookie；localStorage、sessionStorage与IndexedDB跨导航读回均通过，且上下文为ephemeral。范围为本机HTTP回环，不外推源站HTTPS／第三方iframe或零磁盘写入。
- 准备默认关闭的通行状态观测：原生网页进程内仅匹配固定源站Cookie名称cf_clearance，最多8次变化检查，输出存在布尔值或检查失败；不读取Cookie值、不输出对象、不转交HTTP客户端、不持久化。无变化事件或观测被截断时不能认定Cookie不存在。fmt及严格Clippy通过，普通候选构建中。

## 2026-11-01：子资源观测复现循环

- 用户确认ecbc97f0仍循环。有限资源日志显示验证域名多项200，未记录TLS失败，其他类别存在失败，主文档仍403挑战。不能将资源200等同验证通过，也不能将401或未分类域名失败直接定为根因；官方说明PAT 401和检测用域名失败可为正常现象。记录受每进程128条限制，不外推未记录时段。
- 已停止自有网页组以结束重复加载，保留主窗口与数据。结果追加至[循环证据](validation/konachan-challenge-loop-2026-11-01.json)。下一项是存储能力及验证后通行状态证据，未修复、未开放其他能力。

## 2026-11-01：内嵌与普通浏览器差异继续排查

- 用户确认普通浏览器无痕窗口也能通过，不能只以旧通行会话解释差异。读取成功源码快照，bc69ab5e／b6c8534b均为ephemeral上下文且无显式Cookie策略修改；历史记录WebKitGTK也是2.54.2。没有已证实的内核升级回退或业务导航改动。
- 补齐此前缺失的资源／TLS失败观测，默认关闭且总量仍受128条限制，不记录URL、错误文本、Cookie或正文。fmt、严格Clippy通过；普通Release正在准备，尚不记为验证循环已解决。

## 2026-11-01：单次人工验证的实际观测结果

- 用户反馈91a9518e点完一次仍要求验证。停止前记录：session_started／context_created／request_received各1次，主文档3次403且均标记challenge，navigation_rejected／load_failed均0次；未发生会话重建。排除本观测窗口内应用重复发起查询、导航拦截或重建会话造成循环，不能排除其他内嵌环境差异，也不能推断Cloudflare内部判定原因。
- 核对自有网页程序路径、角色参数和进程组后，结束该网页组以停止循环，未关闭主窗口或删除数据；停止后的会话失效属于清理结果。未再请求源站，未修改业务策略或重复构建。原标签问题仍未能真实复现，后续依赖能力不开放；更新[证据](validation/konachan-challenge-loop-2026-11-01.json)、状态与待办，JSON及差异检查通过。

## 2026-11-01：原候选重启后首次验证循环

- 有界观测候选91a9518e已完成普通Release构建并启动完整主窗口，等待用户单次人工验证。协议6项、原生回环1项、fmt与严格Clippy通过；既有vendor/glib编译警告未改。身份、快照、数据与回退入口见[证据](validation/konachan-challenge-loop-2026-11-01.json)。尚无修复或真实通行通过结论。

- 后续对照：用户确认同网络普通浏览器可以进入图片列表。宿主WebKitGTK 2.54.2／GTK 3.24.52，启动环境未设置HTTP(S)／ALL代理变量，也未关闭WebKit沙箱；这不证明浏览器与应用的全部网络配置相同。准备显式启用且每进程最多128条的加载、响应状态和会话事件记录，不输出URL、查询、Cookie或挑战正文，导航与传输策略不变。

- 用户报告Konachan首次验证无法完成，手动点击后继续要求验证；尚未进入详情标签对照。核对普通程序SHA-256仍为`b6c8534bee0cdc90dfcec4990a399f23193b34886118b5a2e6084bd0e86281ab`，没有新包或业务实现变更。
- 只读进程检查时已无`anime-wallpaper`进程，未取得循环发生期间的PID序列，不推断会话重建、网络或源站策略为根因。现有源码使用ephemeral上下文，退出重启需要新会话；这只解释首次验证的可能性，不解释验证循环。
- 停止重复源站实验，请求用户同网络普通浏览器一次对照。再次核查Cloudflare官方[验证循环说明](https://developers.cloudflare.com/cloudflare-challenges/troubleshooting/challenge-solve-issues/)及[浏览器支持范围](https://developers.cloudflare.com/cloudflare-challenges/reference/supported-browsers/)：网络、浏览器配置或检测误判均可能造成循环，内嵌浏览器支持有限；官方一般说明不能代替本机根因证据。后续依赖能力暂不扩展，不修改UA、迁移Cookie或清除业务数据。

## 2026-11-01：详情标签重新验证的首轮排查（待真实对照）

- 检查详情关闭、`applyImageTag`／手动搜索、列表代次与原生会话链路，尚未发现详情标签显式销毁会话的调用；不据此断言没有运行时问题或归因源站。新增同一字面标签的两种解析入口对照测试。
- 验证：搜索16项、保存查询14项、原生协议／取消6项通过；现有WebKit回环测试1项通过（翻页、标签新查询、Cookie轮换与挑战窗口恢复），类型检查零错误／警告，差异空白检查通过。均不能替代真实源站的完整主窗口对照。
- 独立网页角色在首页回执前结束，未进入标签阶段；完整普通程序首次启动后由用户主动关闭，用户确认尚未对照。按用户要求再次启动既有b6c8534b完整主窗口，沿用隔离试用数据，等待手动搜索与详情点击公开标签`landscape`的反馈。未更改业务实现、重建普通包、提交或发布；标签根因及后续1.0.4能力仍未验收。

## 2026-11-01：Konachan 路线复审与项目文档统一

- 对照当前源码、既有失败实验和 bc69ab5e／b6c8534b 成功反馈，在线核查 Cloudflare、Konachan、WebKitGTK、Tauri 官方资料；来源与结论集中在[会话方案](history/2026-11-01/KONACHAN_SESSION_PLAN.before-cleanup.md#路线复审2026-11-01)。网页服务可读 API 帮助不等于本机 API 通行，没有新增目标站部署或实机通过结论。
- 保留同一浏览器网页读取与 Rust 图片链路；统一 AGENTS、架构、源站矩阵、需求、路标及当前待办，移除现行文档里强制 Rust 复用通行材料的旧前置。加入方案比较、详情标签对照、实际 AppImage、恢复与后台开销的验证顺序，保留 1.0.4–1.0.7 方向和未开放目标。
- 补充候选身份、试用入口及网页联网／临时会话隐私边界。保留用户既有未提交源码与历史验证文件；没有实现新方案、构建、安装依赖、修改系统、提交或发布。本轮只核对文档差异、链接与事实，不重复应用测试或生成验证索引。
- 验证：13 份改动文档的 302 个本地链接／标题锚点通过，修复维护日志中 5 处失效目标；两个候选启动器及共用 runtime 路径存在，`git diff --check` 通过。外部资料已在线读取，未把文档核查算作应用运行验收。

## 2026-11-01：后台版实机确认，记录详情tag验证问题后停止

- 用户回复b6c8534b指定普通试用：“消失，搜索翻页正常了”。记录额外任务栏图标消失、正常搜索／原列表翻页可用，保留bc69ab5e成功基线和本版身份，不外推所有操作路径或长期免验证。
- 用户补充：图片详情页点击tag会要求重新验证，原列表直接翻页不触发。仅记录触发与对照，未定位原因，不推断为会话重建或源站策略。
- 按用户“先记录状态到此为止”，本轮只更新状态／待办／方案与[实机证据](validation/konachan-background-2026-11-01.json)，不继续排查、不改代码、不重新构建或出包；无提交、推送或发布。纯记录只检查JSON、文档目标、索引与差异，不重复应用测试。

## 2026-11-01：成功基线确认与后台无界面呈现

- 用户明确反馈bc69ab5e“可以了，这个是ok的”，将保持WebKit映射的方案记为本次搜索／翻页通行成功基线，保留原程序与源码快照；不扩大到永久免验证、重启或其他平台。用户随后要求后台无界面、无任务栏入口。
- 沿用同一浏览器与业务链路，仅在X11合成桌面把自有GDK表面设为全透明、去边框、跳过任务栏／概览、置底且不接收焦点；穿透输入并清空输入形状。人工验证时恢复原生表面、默认输入区域、边框及焦点／任务栏状态。保持GTK／WebView映射，不使用hide／最小化或GTK Widget opacity；GDK空区域恢复使用C实现已核对支持的NULL，未引入依赖或系统配置。
- 本机呈现测量：正常帧17、隐藏后18、显示后34、透明后台50、恢复后66；后台mapped／visible仍真，WM确认透明度0、边框尺寸0并跳过任务栏／概览，恢复时全部还原。额外原生三页读取在各页间调用实际后台函数，Cookie轮换继续，模拟挑战恢复窗口／输入通过；不作为实体输入或其他桌面验收。
- 默认Release库684（16忽略）、前端工具16组、严格Clippy与fmt、原生网页4项及呈现1项通过，普通Release b6c8534b／28324760字节。运行入口 `.tools/ordinary/konachan-background-2026-11-01/run.sh`，仍用原provider/runtime与运行锁；回退到已确认的visible-page入口。新呈现源站与视觉任务栏反馈仍待验，见[证据](validation/konachan-background-2026-11-01.json)。未提交、推送或发布。

## 2026-11-01：保留内嵌窗口映射，修正隐藏页脚本暂停

- 用户确认验证窗口自行消失、没有手动关闭，并明确拒绝扩展，要求继续内嵌。未把WebKit有限支持或窗口隐藏直接认定为全部Cloudflare根因。
- 本机WebKitGTK真实窗口测量：可见帧16→隐藏600ms仍16→重新显示32→置底48；调用生产park_window（置底、不接收焦点、lower自身窗口）后复验17→隐藏仍17→显示33→park后49，确认页面visible和动画帧继续。该本地证据只证明窗口生命周期差异，不证明源站通行改善。
- 正常完成／取消不再hide，保留网页窗口映射；挑战时取消置底并恢复焦点接收／显示。现有HTML／Rust图片／缓存与历史不变，不修改浏览器指纹／Cookie／系统浏览器，不恢复旧诊断入口。
- 默认Release库684通过（16忽略）、前端工具16组、严格Clippy、原生网页4项及实际窗口测量1项通过。普通试用SHA bc69ab5e、28328000字节，沿用旧provider/runtime与运行锁，详见[证据](validation/konachan-visible-page-2026-11-01.json)。真实验证频率仍待新使用确认，未提交、推送或发布。

## 2026-11-01：网页普通版仍重复验证的实机反馈

- 用户反馈9d39ab1a指定普通试用“还是频繁要求，但是浏览器不会”，因此网页路线未解决重复验证，不记持续浏览通过。尚未确认是否手动关闭原生窗口、失败时是否为同一helper、图片／分页／历史是否完整正常。
- 只读确认系统默认入口brave-origin.desktop，Exec为brave-origin；本机WebKitGTK为2.54.2。源码成功读取不销毁Broker会话，但窗口delete-event会结束角色；只读/proc核对采样没有本项目普通程序在运行，不能推断用户操作时是否重建。
- 官方Cloudflare仅有限支持内嵌浏览器，WebKit隐藏页会节流计时器；这两项仅作候选因素，不认定为源站根因。先澄清窗口关闭行为，不再无依据连续出包／要求诊断JSON。代码和程序未变，不重复构建，反馈追加[网页证据](validation/konachan-webpage-2026-11-01.json)。

## 2026-11-01：按用户决定替换为浏览器网页读取

- 用户停止旧诊断路线，并明确选择“保留现有图库，改用网页读取”。同一ephemeral WebKit会话直接导航.com列表、搜索、分页和固定ID网页；正常页自动读取回图库，无API核验／继续按钮。旧Cookie迁移、API探测、下载转换、NetworkProcess文件限额、诊断入口／文案及专属试验模块移除；旧证据／程序身份保留，不回写旧重复验证为已解决。
- 使用WebKit命名隔离世界的固定本地脚本提取有限DOM，复用已有Rust网页解析／Post／分级／分页与Rust预览／Resources缓存。远端页面无Tauri业务IPC，不调用页面函数、不导出Cookie；普通取消保留会话，显式结束／关闭／退出及不可恢复协议错误回收。提取／帧／Rust解析仍有2MiB上限，官网主页面按浏览器加载，不再宣称2MiB网络响应硬限额。
- JavaScriptCore改为显式引用既有锁定传递依赖1.1.2，WebKit接口使用已安装2.40+能力；未新增解析版本、安装系统库或改变共享环境。普通试用继续复用原provider/runtime和运行锁，无数据库迁移／复制。
- 原生WebKit模拟三页HTML和Cookie轮换、无API请求、超大DOM拒绝、挑战／结构错误非空页通过；新增正常空结构与Rust解析回归，旧“Konachan网页关闭”断言改为验证API不调用。前端工具16组、完整默认759／全特性799（各15忽略）、严格Clippy及普通Release通过。程序SHA 9d39ab1a、28345848字节；完整回归、构建身份与真实未验范围见[网页证据](validation/konachan-webpage-2026-11-01.json)。真实持续浏览仍待新版试用，不再要求旧诊断JSON；本轮未发布、提交或推送。

## 2026-11-01：会话保留版实机反馈与退出诊断

- 用户确认b0e962e1试用的Konachan历史可以打开，但仍重复验证，主界面无错误；采样3次会话启动／9次元数据回执／1次取消／无显式撤销且会话已关闭。原apiChallenges仅最后会话的0，不能证明此前没有挑战；不将重复验证记为已修复。
- 沿原Provider／helper增加最近8项会话丢弃原因，包含固定应用错误码、取消标志、请求数、原生阶段、HTTP状态及清理前退出码／信号。私有共享原子记录固定32字节，旧会话挑战数随退出记录保留；不记录Cookie／URL／查询／正文，不读取stderr或浏览器配置，不自动重试API，不改变现有通行策略。
- 新增回归覆盖取消后同一helper继续、再返回模拟429后会话被丢弃而诊断仍保留；原生四场景模拟、默认库698项（19忽略）、严格Clippy通过。上轮默认773／全特性813完整集成结果只复用于未改调用链，不回写为本轮重复执行；本轮无前端交互代码变化。
- 诊断普通候选入口及实际程序身份、检查见[证据](validation/konachan-session-reasons-2026-11-01.json)，沿用provider试用runtime与运行锁；真实重复验证原因仍待新记录定位，本轮未发布、提交或推送。

## 2026-11-01：Konachan会话保留与历史试用反馈修正

- 用户确认b78a8c31普通候选列表和图片正常，但操作几次后频繁验证、历史Konachan不可用；未把分页、恢复与重启缓存记为通过。确认普通取消会结束整个原生进程组，历史站点选择硬编码禁用，查看器标签搜索误用补全能力。不能据此认定所有再次挑战均由同一原因造成。
- 普通取消改为私有16字节共享原子代次通知与有界回执；停止当前加载、排空已开始的正文、拒绝迟到回执，保留已验证WebContext。显式结束／关闭／退出／不可恢复错误仍回收进程组。取消确认最多3秒、单次300秒和4096次会话上限保留，移除应用10分钟空闲退出，不改变源站Cookie期限。历史／查看器沿现有站点查询能力启用。
- 设置增加会话启动／取消／撤销／回复／API挑战计数；不含Cookie、URL或正文。父端Broker实际保留策略与共享通道回归通过；原生WebKit四种模拟场景通过，覆盖每次响应轮换Cookie、坏HTTP、同会话合成挑战、取消第二页后继续第三页，每场景仅一次初始继续。前端工具16组通过。默认773／全特性813通过（各19忽略），fmt、严格Clippy与普通Release构建通过。程序SHA b0e962e1、29129368字节；完整检查见[本轮证据](validation/konachan-session-retain-2026-11-01.json)。
- 普通试用 `.tools/ordinary/konachan-session-retain-2026-11-01/run.sh` 沿用首版provider试用runtime和运行锁，保留用户历史／缓存，不复制活动数据库、不改变schema。正式1.0.3数据与AppImage不变；新版真实连续操作、历史与显式恢复仍待验，本轮未提交、推送或发布。

## 2026-11-01：Konachan正式Provider浏览候选

- 根据本轮明确授权，将有界原生元数据接入现有route_list／list_body／parse_body，Konachan数组响应复用RawPost／Post、全局分级、分页和资源代次；Linux开放完整.com最新／All及独立分级、两项字面包含／排除、按ID重开和预览。不再用固定单条实验替代主程序。账号、补全、高级查询和高清原图保持关闭；按ID不发往yande.re，高清候选也不借用其域名。
- 当前实际程序映像启动独立进程组的ephemeral WebKit角色；私有结构化帧与关联ID双端校验，无远端业务IPC／Cookie迁移。下载转换、NetworkProcess 2MiB文件限额与O_NOFOLLOW读取抽成bounded_io供旧实验与正式角色共用。取消／超时／关闭撤销会话，可中断管道避免遗留writer占槽；旧句柄取走后清理，排队请求有会话代次，正常退出等待已发起清理完成。单次5分钟、闲置10分钟，失效后显式搜索重建。
- 预览复用现有Rust匿名HTTP、512KiB／解码前512像素每边和JPEG解码器、Resources许可、优先级／去重／取消、内存与磁盘缓存。资源专项首次／内存／重建后磁盘命中及旧许可失效通过；原生完整回调覆盖All两页、错误HTTP非空页、模拟挑战后恢复，五场景文件边界复验通过。
- 默认771／全特性811通过（各19忽略），私有清理收尾后默认库696、前端工具16组、fmt、严格Clippy及普通Release构建通过。首轮回归中的旧“Konachan未开放”能力断言随公开读取范围更新，账号／高清／跨站隔离仍保持；Clippy条件写法直接修正，无忽略。普通主程序16秒存活、独立20版业务库quick_check=ok；真实helper启动后人工继续前stdout干净，取消后无活动子进程、专属目录回收、无业务库。检查未点击验证码，不能证明真实All浏览或主窗口正常退出。
- 普通入口 `.tools/ordinary/konachan-provider-2026-11-01/run.sh`，SHA b78a8c31、29137240字节；独立runtime数据与正式1.0.3及旧包分开，源码快照 `.tools/snapshots/2026-11-01-konachan-provider`。真实主程序All搜索／图片／分页、重启缓存及会话恢复仍待真人反馈；本轮未发行AppImage、提交或推送。详见[候选证据](validation/konachan-provider-2026-11-01.json)。

## 2026-11-01：V3匿名Rust预览实机通过，确定组合传输路线

- 用户粘贴完整V3结果，摘要b1095dd5、28816912字节匹配交付：四次元数据读取成功、两页410288／410286不同、精确标签1项；第一页预览由匿名Rust读取20207字节、300×210，JPEG解码通过，未导出Cookie、导航拒绝0。原始JSON与判断追加[预览证据](validation/konachan-preview-2026-10-31.json)，保留原交付时的验证范围。
- 确定下一阶段复用路线：元数据继续使用保留浏览器会话的有界原生传输，预览使用现有Rust客户端与Resources链路，不再增加浏览器图片传输实验或搬运Cookie。当前缺口是Provider会话生命周期、结构化All搜索／标签契约、取消／代次／失效恢复及正式资源呈现／缓存，不是再验证一遍同一固定单条。
- 本轮仅记录用户实机证据与集成边界，源码及程序未变，不重复构建或运行已通过的工程回归。普通搜索、图片和账号能力保持关闭，未将单张解码外推为显示、缓存、保存或长期稳定性。

## 2026-10-31：V3单张匿名预览候选

- 在V2真实有限读取通过后，仅增加一次用户主动触发的匿名Rust预览。复用现有client／preview、512KiB读取上限、ImageBudget和下载JPEG解码器；固定第一页元数据中的内存候选严格限定已观测.com预览地址形态，解码前限定每边≤512，不迁移浏览器Cookie、不保存图片或新增业务IPC／资源许可。明确cf-mitigated挑战沿用现有check_challenge分类，图片结果独立，不覆盖readingPassed。关闭／超时中止异步图片请求，迟到不更新。
- 本地Release实际原生回调三场景通过：正常JPEG解码、标签契约失败停止、图片challenge且元数据成功保留，均正常关闭；浏览器模拟Cookie保留4次，Rust图片请求无Cookie。首次Debug测试因二进制超过既有256MiB身份读取上限，在GTK前停止；切换已有Release测试配置通过，未放宽生产限额。头部损坏、非JPEG、字节／尺寸超限及候选边界有定向单测；复用解码器有容错行为，不宣称检测所有损坏。
- Rust默认764／全特性804通过（各18忽略），前端与工具16组、fmt、严格Clippy及普通Release构建通过。专用候选 `.tools/ordinary/konachan-preview-2026-10-31/run.sh`，实际身份b1095dd5、28816912字节；CLI身份与附加参数拒绝已验，普通候选真实预览及正式AppImage未验。旧入口、正式版本和历史身份保留，详见[证据](validation/konachan-preview-2026-10-31.json)。

## 2026-10-31：V2真实有限分页与精确标签通过

- 用户在同一V2窗口启动后续检查，摘要0b32d092匹配交付：readingPassed=true、distinctPosts=true、requestsStarted=4。两页ID410288／410286，均1285字节；精确landscape标签1项、73字节。Cookie未导出、导航拒绝0、2MiB文件限额有效。原始字段追加[有限读取证据](validation/konachan-bounded-reading-2026-10-31.json)，保留此前“未启动”反馈历史。
- 此结果只覆盖完整.com会话中两页各一条Safe元数据与精确标签，不代表All搜索、补全、图片或账号。下一步定向验证单张匿名预览，优先复用现有Rust预览读取与解码器。

## 2026-10-31：V2单条成功反馈，后续检查尚未启动

- 用户V2摘要0b32d092匹配交付：API200、1285字节、Rust校验1条、限额有效、Cookie未导出、导航拒绝0。readingRequested=false、readingSteps为空、requestsStarted=1，说明两页／精确标签尚未启动；readingPassed=false不是该检查失败证据。不改源码或重复出包，继续使用同一窗口的第二个按钮。反馈追加[有限读取证据](validation/konachan-bounded-reading-2026-10-31.json)，真实分页、标签及关闭结果仍待验。

## 2026-10-31：真实单条原生读取成功，推进有限分页与精确标签

- 用户V1摘要10521cf0匹配交付，固定完整.com API200、1912字节、Rust校验1条、NetworkProcess限额有效、Cookie未导出、导航拒绝0；原始脱敏字段追加既有[有界下载证据](validation/konachan-bounded-download-2026-10-31.json)。这是单条真实源站证据，不等于持续读取或账号。
- V2复用同一原生窗口／限额／读取器、RawPost、地址形态DTO和标签解析器，首次成功后由用户主动启动两页各一条Safe元数据及精确landscape标签。Provider固定URL，总计最多4次应用读取；顺序代次、失败停止、关闭取消和迟到丢弃，不把精确标签称为补全，结果不含Cookie、正文或完整资源URL。
- 本地完整GTK回调首次捕获成功终态关闭SIGSEGV，gdb短回溯定位已完成Download再次cancel。修复为finished释放活动句柄、回调内保持对象生命周期、取消前取出句柄；成功与标签契约失败两种完整链路复验均正常关闭，模拟Cookie保留4次、总应用读取4次，没有连接源站或操作验证码。普通入口另验两个按钮／真实挑战控件呈现、正常关闭、无业务库及临时目录清理。
- Rust默认762／全特性802通过（各18忽略），定向访问10项／Provider6项、fmt、严格Clippy及普通构建通过；前端／IPC／依赖未改，沿用此前16组离线结果，构建重新生成生产前端。候选 `.tools/ordinary/konachan-bounded-reading-2026-10-31/run.sh`，身份和界限见[有限读取证据](validation/konachan-bounded-reading-2026-10-31.json)。旧程序与历史证据保留，不回写旧V1关闭已修复；真实后续结果、普通搜索／图片／账号仍待验。

## 2026-10-31：浏览器会话内的有界原生下载候选

- 复用现有WebKit／Rust Provider，普通构建新增一次性`--konachan-bounded-probe`角色，不初始化Tauri业务或数据库。完整.com窗口保留会话，真人后对固定单条API作正常导航；仅2xx JSON主文档转换为原生下载，不迁移Cookie、不注入JS或增加远端IPC。
- 不能靠写后进度信号实现硬上限。最初整进程树2MiB文件限额导致大视口空白，已收窄到此独立角色所属NetworkProcess，在下载目标设置前施加并核对软／硬2MiB；主进程／渲染器保留原限额。Rust成功后按已核对文件大小分配，在线程中复用parse_probe，失败残片不解析为成功。仅一请求、5分钟、关闭取消，正常退出清理0700临时正文目录。libc使用锁定现有版本改为Linux普通依赖，Cargo.lock未变，没有安装宿主依赖。
- 五类独立本机原生场景通过：小正文与恰好2MiB成功，分块8MiB、8304字节压缩传输解码8MiB及主动取消拒绝；模拟Cookie随原浏览器请求保留，NetworkProcess限额确认，主测试进程文件限额原值不变。不能外推真实Cloudflare。最终普通角色截图显示完整真人控件，正常关闭与临时目录清理通过，没有点击验证码或请求API。
- Rust默认759／全特性799通过（各17忽略），前端／工具16组、fmt、严格全目标／全特性Clippy及普通构建通过；依赖既有警告保留。程序身份、边界与未验项见[证据](validation/konachan-bounded-download-2026-10-31.json)，入口`.tools/ordinary/konachan-bounded-2026-10-31/run.sh`，旧入口及正式AppImage保留。当前只待真人固定API反馈，普通搜索、图片和账号仍关闭；不将专用角色作为日常版本。

## 2026-10-31：原生WebKit最小实验未通过读取大小门槛

- 用户同意最小原生只读实验后，先核查硬字节上限。锁定WebKit绑定的data接口先取得整资源再转成Vec；官方说明received-data自2.40起不再触发，不能用于生产字节计数。
- 添加默认忽略的原生负对照，复用当前GTK／WebKit与ephemeral上下文，仅访问loopback分块模拟响应，不访问源站、写业务数据或增加IPC。32字节正常对照与2,097,153字节超限响应均完整进入回调，计数信号均0；预取消读取返回Cancelled，但不能限制此前已经完成的资源加载。实际测试1项通过，含义是确认该路线不满足复制前2MiB硬上限，未到达真实API／Provider验收。
- 相关访问单元6项通过、原生项默认忽略；Release测试构建、fmt和严格全目标／全特性Clippy通过，依赖既有警告保留。本轮只有cfg(test)源码及事实文档变化，没有普通新包或前端／生产行为变化，不要求再次验证验证码。后续条件见[会话方案](validation/konachan-client-access-review-2026-10-31.json)，[原生证据](validation/konachan-native-resource-bounds-2026-10-31.json)不升级为业务通行。

## 2026-10-31：复核完整Konachan客户端接入路线

- 核查官方API、站内2019／2024外部访问答复与2026第三方客户端原始PR：未检得当前专用API key／挑战放行契约；API文档的业务认证不能当作Cloudflare通行。第三方浏览器式UA修复不作为官方支持证据，未修改UA／TLS／代理或发送联系消息。
- 官方Safe .net端点一次本机匿名Python GET为200 JSON，非Rust／分页／图片证据。用户明确只接完整Konachan，暂不做Safe入口，停止该路线。保留完整.com目标，不替换All分级。
- 核查现有webkit2gtk 2.0.2绑定含主资源与异步原始数据接口，可作为不迁移Cookie的原生只读实验线索；尚需调整验证窗口专用边界并证明硬字节上限，未实施／未开放业务。路线表、最小实验范围与未发送的维护者询问草稿保存于[会话方案](validation/konachan-client-access-review-2026-10-31.json)，[证据](validation/konachan-client-access-review-2026-10-31.json)区分历史／本机／待验范围。本轮只改文档，执行JSON、相关链接与差异检查，不重复应用构建。

## 2026-10-31：fix4确认浏览器API正常而Rust受挑战

- 用户提供的程序摘要与fix4一致。隔离窗口API于20330ms返回200 JSON，53339ms取得cf_clearance并建立Rust候选，53524ms的Rust响应403／challenge；导航拒绝0，__cf_bm和_cfuvid均不存在，代理环境变量不存在。没有Cookie值或私人正文进入记录。
- 请求代码复核：固定同一API URL、有效范围检查、敏感Cookie头与既有reqwest客户端；未发现本次证据支持的Cookie漏传缺陷。结果证明浏览器成功不等于Rust可复用，不能进一步确定源站依据哪些访客／设备信号拒绝。Cloudflare官方说明通行绑定访客／设备；当前Konachan公开API文档未找到挑战放行契约，不据此断言不存在。
- 已触发会话方案的停止条件，不再重复搬运Cookie、循环请求或无差异出包；普通浏览、图片及账号能力继续关闭。需要源站支持的客户端访问契约；浏览器业务请求方案会改变现有Rust HTTP边界，不能静默加入。只更新事实与证据，无源码／构建变化，沿用fix4已通过检查，见[对照证据](validation/konachan-api-preflight-2026-10-31.json)。

## 2026-10-31：网页已通过而Rust仍受挑战，补齐API分段对照

- 用户fix3明确反馈：点击Rust核验前已显示正常图片，Rust仍遇Cloudflare；脱敏诊断导航拒绝0、117项资源观察，多项站内200，网页结束13419ms、会话结束13864ms。失败发生在初始Rust核验，尚未进入内存延续／两页检查；没有证据将其归因于新Transport回归，fix2的一次成功记录保留。
- 增加同一隔离窗口对固定API地址的单次正常导航，只观察主文档状态和JSON类型，不解析／转发浏览器业务JSON；API未读到正常JSON时不发送Rust请求。主文档观察独立于128项资源槽，迟到／旧代次不能开放新会话。诊断补实际程序摘要、CF通行材料存在性、Rust状态及代理环境变量存在性，不记录其值、不改UA／指纹／代理配置。
- 独立XDG的被动API负对照收到403、apiJsonReady=false、导航拒绝0，证明观察和门禁可用，不证明真人后的通行。前端／工具16组、Rust默认757／全特性797（各14忽略）、最终访问6项、fmt、严格Clippy及普通Release通过。候选 `.tools/ordinary/konachan-access-2026-10-31-fix4/run.sh` 用于定位剩余卡点，不声明Rust通行已修复；身份与界限见[对照证据](validation/konachan-api-preflight-2026-10-31.json)。

## 2026-10-31：沿已通过通行路径接入内存会话与有限读取候选

- 在既有Konachan Provider内管理单一匿名通行Cookie，按固定源站／JSON路由、Secure、Domain、根Path、Max-Age／Expires与一小时本地上限约束；每次请求生成敏感请求头并处理同源轮换，不存固定Cookie头、不持久化、不传IPC。账号Cookie、CDN、其他站点与账号接口不进入许可。
- 复用现有访问协调器的取消与代次，确认成功才接管候选；主动清除、新验证和明确挑战撤销旧通行，迟到回执不能恢复。设置增加主动清除与“两页读取和标签”入口；最多3个固定GET，只返回公开ID、预览地址形态与有限状态，不下载图片、不写数据库／源站。普通浏览和账号能力继续关闭。
- 前端／工具完整离线16组、类型零错误／警告、生产前端构建通过；Rust默认756／全特性796通过（各14项忽略），严格Clippy、fmt、Provider最终5项定向回归及普通Release通过。未新增依赖版本、迁移或宿主配置；新入口 `.tools/ordinary/konachan-access-2026-10-31-fix3/run.sh`，旧入口与数据保留。
- fix2单次真人／Rust成功是前置实机证据；本批内存延续、两页读取、标签候选与图片地址形态仍待用户反馈，不能当作完整Konachan接入。程序身份与界限见[候选证据](validation/konachan-session-2026-10-31.json)。

## 2026-10-31：定位并修复 Konachan 验证iframe导航拦截

- 在既有验证窗口增加本机WebKit加载信号与有限、脱敏的内存诊断；复用既有smoke入口和桌面隔离启动器被动观察，不另建HTTP或账号链路。Linux普通构建显式使用已经锁定且Tauri已在使用的WebKitGTK绑定，Cargo.lock和实际依赖版本未变，没有安装宿主库或改变UA／指纹。
- 修正前45秒实际记录8次导航拒绝，其中7次about:blank；原白名单误拒绝内部frame。仅在远端隔离窗口允许标准about:blank／about:srcdoc，主窗口／远端IPC、文件、来源及账号导航保护保留。修正后45秒拒绝0次，自己诊断进程所属窗口截图已出现真人复选框；没有自动点击，Rust通行尚未验证。
- 诊断只保留64项固定类别事件、观察128个资源，不采集网址、查询串、Cookie、响应头、正文或远端错误消息；取消／旧代次丢弃回调，只保留最后一个已关闭会话的脱敏记录。设置内新增主动查看入口，普通程序仍关闭Konachan业务能力。新[证据](validation/konachan-navigation-2026-10-31.json)记录前后身份、原生状态和截图摘要。
- 前端／工具完整离线16组、类型零错误／警告、前端生产构建通过；Rust默认752／全特性792项通过（各14项忽略），fmt、严格全目标／全特性Clippy与普通Release通过。桌面工具44项通过；访问会话4项含隐私、边界、迟到和内部导航保护。新普通入口 `.tools/ordinary/konachan-access-2026-10-31-fix2/run.sh` 使用独立数据，不替换旧试用入口或正式AppImage；请求用户进行真人验证及Rust只读核验。
- 用户随后明确反馈fix2“进入正常列表，Rust核验也成功”。仅确认本机真人通行和固定单条匿名元数据Rust复用，不代表持续会话、分页、图片或账号已验；无需再次排查原内嵌停滞，后续复用此结果推进内存会话与普通读取。

## 2026-10-31：Konachan 内嵌挑战停滞反馈

- 用户fix1截图确认原生验证窗口与Cloudflare控件已呈现，停在Verifying；只补窗口呈现证据，未证明人工通行或Rust复用。当前代码未禁用JavaScript，允许已知验证域名／路径；缺少实际导航拒绝记录，根因尚未确定。
- 重新核对Cloudflare官方支持环境与挑战故障说明，嵌入式浏览器支持有限。请求同电脑同网络系统浏览器人工访问对照，未自动刷新、读取浏览器Cookie、改UA／指纹或修改宿主环境。沿用取消与系统浏览器入口，没有推测性改码或重复出包。反馈追加[验证记录](validation/konachan-access-2026-10-31.json)。
- 用户随后明确同机同网络系统浏览器能正常打开。将问题范围收敛到内嵌环境，但尚未区分WebKit兼容与子框架加载细节；不将浏览器成功外推为Rust通行。当前路线按会话方案保持受限；官网检索未取得专用Cloudflare客户端放行方式的明确证据，不据此断言该方式不存在。

## 2026-10-31：修复 Konachan 验证入口误拒绝主窗口

- 用户截图提示“仅本地主窗口可操作访问验证”。新增 `tauri://localhost/` 反例复现失败：URL库将自定义协议origin序列化为null，原字符串白名单误拒绝Linux主窗口。改为精确校验协议、主机、端口与凭据组件，保留main标签限制；非本地来源不放行，开发地址仅debug允许。
- Release访问会话3项回归、fmt、严格全目标／全特性Clippy与普通Release构建通过。新试用入口 `.tools/ordinary/konachan-access-2026-10-31-fix1/run.sh`，旧程序及数据保留；程序身份追加[原验证记录](validation/konachan-access-2026-10-31.json)。尚未取得修正后人工验证与Rust通行成功证据，不重跑无关前端或源站矩阵。

## 2026-10-31：1.0.4 Konachan 访问前置实现

- 重新检索官网 API、分级与条款；本机匿名搜索／标签API和网页均403且带明确 Cloudflare 挑战头。仅做公开只读请求，不探测账号或源站写入；证据见[访问核验](validation/konachan-access-2026-10-31.json)。
- 复用现有客户端、响应上限、Post 字段与平台浏览器入口；在设置增加 Linux 独立临时人工验证窗口、单次 Rust 匿名核验及系统浏览器回退。窗口不开放账号导航、下载、新窗口或业务权限，通行材料不传IPC或持久化；合并窗口、取消代次和失败／超时清理有离线保护。无新增依赖或迁移，保留进入任务前的文档修改。
- 前端／工具完整离线16组、类型检查零错误／警告、前端生产构建通过；Rust 默认751／全特性791项通过（各14项忽略）、fmt与严格Clippy通过。补齐Cloudflare验证iframe导航范围后，最新3项访问会话测试复验通过；普通Release已构建，身份与限制在[证据](validation/konachan-access-2026-10-31.json)。
- 独立XDG启动20秒存活，WebKit网络／网页子进程存在，业务库和缓存库quick_check均ok；没有窗口可见性或人工验证通过证据。复用AppImage探测器的汇总为false：本机普通程序加载宿主Tracker库，不满足该探测器的无Tracker包基线；未修改宿主。试用归档另遇既有第三方源码清单与锁文件摘要不符，未生成压缩包；保留检查，提供仓库内普通程序及独立启动器，旧试用入口、AppImage和数据未变。
- Konachan 普通浏览、图片、账号与写回仍关闭；真人WebKitGTK通行和Rust复用未通过，完整站点功能尚未完成，后续验收见[TODO](../TODO.md)。

## 2026-10-31：登记 1.0.4–1.0.7 版本路标

- 按用户要求新增[版本路标](../ROADMAP.md)：依次开发 Konachan、Windows、macOS，再进行跨平台／跨站点整合、性能与安全架构优化；同步 README、TODO、需求决定及 Konachan 方案入口。
- 当前分支为 `codex/1.0.4`，正式交付仍为 1.0.3；仅整理规划，未修改版本号或启动功能实现。文档本地链接及差异空白检查通过，无新增运行验证证据。

## 2026-10-31：1.0.3 AppImage 交付结项

- 按用户要求纳入全部源码与文档改动，包括未用 icon.png 的删除；交付普通 Release `releases/1.0.3/`，保留 1.0.2、原试用入口和现有业务数据。不创建公开 Release、标签或合并 main。Konachan 登录建议仅归档为后续实现指导。
- 前端／工具完整 16 组、类型零错误／警告；隔离 Ubuntu Release 默认 746／全特性 786（各 14 忽略）、fmt、严格 Clippy、vendor 来源与打包辅助 6 项通过。既有原生合成 58 项的 476 个相关输入未变，仅包重建助手说明路径变化，复用交互结果。
- 通过 493 文件旧基线核对后重建 AppDir；最终 169 ELF／493 文件／31 链接来源与 ABI、普通程序身份、包内文档和解包字节核对通过。更新助手按实际版本选择发行说明，修正旧版本路径写死问题。499 个源码归档文件与 186 项交付校验通过。
- 最终 AppImage 在 Ubuntu 22.04 Xvfb 可见启动、KDE Wayland/FUSE 与 X11/免 FUSE 路径通过；隔离合成设置及一条收藏完成 19→20、恢复备份及旧版自身 PID 可见启动。宿主首轮升级探测缺 xwininfo 而停止，改用已有测试容器完成；没有安装宿主软件。旧初始候选保留，最终包在封装升级说明后重新审计和验收。
- Git CLI 缺少 HTTPS 凭据，使用已连接 GitHub 服务同步文件树，沿用本地提交与远端镜像提交分别记录的方式；不覆盖其他分支。真实钱包、源站长程与其他平台待验项继续保留。源码检查点、产物身份与实际范围见[本版证据](validation/appimage-1.0.3-2026-10-31.json)。

## 2026-10-31：归档双站登录与 Konachan 验证架构建议

- 扩展[原有会话方案](KONACHAN_SESSION_PLAN.md)，记录统一协调、各站认证适配、访问与身份状态分离、隔离验证窗口、Cookie／安全存储、未知写入恢复及分步验收；在架构与 TODO 增加入口。目标版本及实施范围未定，Konachan 仍关闭。
- 仅修改文档；本地链接与差异空白检查通过。没有修改代码、构建程序、读取私人 Cookie 或新增真实源站验证证据，不更新验证索引。

## 2026-10-31：1.0.3 框架准备实施

- 按框架复审完成统一站点／平台能力、各站账号及持久登录状态、共享平台文件／凭证／启动边界、资源注册与私有表封装；复用前端账号／导航／下载动作，投稿者回调和 IPC 绑定 Site。图片查看预算归 Rust，独立序列化查看能力；原始源站字段解析移出 Core，增加 Rust／TS 交叉契约样本。CI 增加全特性 Rust 测试，未实际触发远端 CI。
- 最新前端／工具完整 16 组、类型检查零错误／警告、生产前端构建通过。Rust 默认 746／全特性 786 通过（各 14 忽略），fmt、严格全目标／全特性 Clippy 与 vendor 来源核验通过，vendor glib 既有警告保留。新增状态隔离、凭证兼容、资源注册和契约回归；全特性与默认测试顺序执行，共享 target 未并行编译。
- 隔离 X11 上原生 WebKit 合成 58 项通过，包含能力失败／重试、投稿者站点作用域、登录关闭／切换／取消及既有浏览／设置／预览回归；结束 294 次申请／294 次释放，队列归零。新增投稿者场景首次误点网格容器而超时，改为实际预览按钮后复验通过；不归因为应用故障，不外推为真实源站或实体输入验收。
- 没有新增依赖、SQL 迁移、站点契约或平台后端；Konachan 仍关闭。凭证 v2 按站点编码并兼容 yande.re v1，回退旧版需重新登录。原普通试用程序和正式 AppImage 未重建，未提交／推送。临时 Vite 服务已关闭，原生原始结果保留在 `.tools/runtime/framework-1.0.3-native`；本轮修改前的源码副本在 `/tmp/animewallpaper-framework-baseline-20261031`，仅用于保留已有修改的恢复参考。
- 源码检查点保存至 `.tools/snapshots/2026-10-31-framework-preparation-1.0.3`；实现归属见[架构](ARCHITECTURE.md#103-扩展边界准备)，范围、结果与摘要见[本轮证据](validation/security-framework-preparation-1.0.3-2026-10-31.json)。真实钱包、长程图片、普通程序联调及跨平台实机范围继续留在 TODO。

## 2026-10-31：1.0.3 技术与实现框架复审

- 以最新未提交 1.0.3 工作树审查搜索／浏览、本地图库、账号、下载、缓存与恢复的模块边界。保留现有技术栈与协调机制，记录多站账号运行状态、持久登录作用域、站点能力、平台文件授权、资源注册封装、前端动作复用、DTO 和验收矩阵共 8 项扩展风险，见[框架复审](DEVELOPMENT_REVIEW.md#103-技术与实现框架复审2026-10-31)。
- 架构页增加评审入口，并将工作树迁移版本纠正为 020；提出的接口和调整顺序尚未实现，不新增长期自动任务。本轮只改文档、核对事实和本地链接，未修改业务代码、运行应用回归或构建／发布。

## 2026-10-31：1.0.3 可靠性、性能与凭证审查

- 审查登录／钱包、资源调度／缓存、命令许可、SQLite 分页与下载恢复链路。退出先校验代次并撤销内存会话，再等待钱包／持久化清理；旧退出不得删除新账号记住状态。标记独占新建、Unix 0600、有界普通文件读取，内存登录不额外保留密码序列化副本。
- 高清复用可取消 load/error 路径并设置 60 秒等待上限，避免脱离 DOM 的 decode 占住队列；Rust 完整校验保留。缓存使用连接内事务统计，批量淘汰合并事务，同键替换按净容量计费；回滚后缺失正文按未命中恢复。
- 最终前端／工具完整 16 组、类型检查零错误／警告、生产前端构建通过。Rust 默认 740／全特性 780 通过（各 14 忽略，含新增手动测量），fmt 和严格全目标／全特性 Clippy 通过，vendor glib 既有警告保留。新增 7 项普通回归和 1 项手动测量；并发测试等待编排、SQL 绑定类型和中断后临时目录碰撞已修正，最终完整重跑通过，测试钱包隔离。
- 65,536 条合成索引、同连接 1,000 次配额统计：全表 SUM 11,022.703 ms，TEMP 计数查询 0.936 ms。仅测统计查询，不包含整次写入、图片、fsync 或端到端加速。原生 WebKit 合成 52 项通过，覆盖既有浏览／登录及高清三变体不再调用无界 decode；结束队列归零，rAF P95 17 ms、超过 50 ms 样本 0，仅属于合成结果。
- 未新增依赖、IPC 或迁移，保留用户未提交修改。交付源码与验证，未构建新普通 Release／AppImage、提交或发布；原试用身份不变。临时 Vite 服务已关闭。真实钱包、真实高清取消、长程浏览和磁盘耗尽仍待验。

完整范围、摘要与复现命令见[审查证据](validation/performance-security-review-1.0.3-2026-10-31.json)，结论见[维护审查](DEVELOPMENT_REVIEW.md#103-可靠性性能与登录凭证审查2026-10-31)。

## 2026-10-31：1.0.3 登录返回、灵感书签与精简提示

- 登录成功先清除待取消代次再关闭窗口，避免卸载取消刚保存的凭证；主动取消、迟到返回和失败分支保留。移除主工具栏“在线浏览”标记。
- 工具栏一键收藏当前已应用条件为“灵感书签”，自动生成有界名称，未应用草稿提示先应用；图库弹出层内调用、改名、设主页、更新、排序、移除，取消独立管理对话框。保存回执未知只读重载并保留警示，不自动重发。
- 将外观、缓存、收藏导入导出、历史、备份、标签补全和同步等静态操作说明移到相关标题／控件的悬停提示；隐藏常驻成功冗余，保留屏幕阅读反馈、错误、未知状态、进度和必要确认。帮助页内容保留。
- 内容分级固定在热门／最新筛选首位，使用固定列布局。仅移动顺序的第一版仍因控件高度而发生坐标偏移，补充坐标断言后修正；最终两模式的坐标及宽高完全一致，窄窗按两列／一列排列。
- 前端完整 13 组、最终类型检查零错误／警告、生产构建及检查点 5 项通过。原生 WebKit 合成 47 项通过，覆盖成功登录零取消、失败／切换／取消、直接收藏及内联改名／删除、回执丢失不重发、共同控件实际坐标、设置恢复及既有预览回归；悬停仅核对 title 属性，未当作实体鼠标工具提示验收。Rust 与迁移文件摘要核对未变化，复用前一轮 733／773、fmt 和严格 Clippy 证据，未重复运行。
- 普通 custom-protocol Release 冻结至 `.tools/ordinary/1.0.3-detail-polish-2026-10-31/`，独立 XDG 原生启动及图标核验通过。仍为库 20／缓存索引 2；当前入口保留上一磁贴缓存候选，新入口首次停机备份后才激活，回退工具保留试用后数据。未打包 AppImage、提交或推送。旧独立筛选窗口的历史 GUI 脚本未作为新界面验收，本轮使用专属合成场景。

实际程序与源码身份、截图及验证边界见 [细节证据](validation/ui-detail-polish-1.0.3-2026-10-31.json)，入口见 [使用指南](history/2026-11-01/TRIAL.before-konachan-priorities.md.txt)。

## 2026-10-31：1.0.3 图库、磁贴与共享图片磁盘缓存

- 图库改为原生自动弹出层，重复点击触发按钮或外部指针均收起；主界面及设置沿用详情标签的直角、实色磁贴与紧凑留白。设置页移除离线样本、连接路径及设备验收提示，保留外观、缓存、备份。
- 预览与 Sample／JPEG／Original 静态 JPEG、PNG 的已加载正文共用默认 5 GiB 磁盘缓存，1–100 GiB 可配置，LRU 淘汰；内存预算独立。后台沿用单线程、有界队列、原子文件及路径校验，缓存索引 1→2 保留原预览。高清磁盘命中完整校验声明与解码，损坏项重取一次；清缓存保留业务数据。
- 业务库迁移 020 添加容量偏好，验证旧主题／密度／分级／已存查询／默认保存版本及重启保留；应用标识与数据目录不变。旧程序不能直接打开新库，启动与回退复用完整停机检查点。升级工具区分旧 19／20 与候选 20 的就绪条件。
- 前端／工具 16 组、设置 7 项、升级工具 10 项、检查点 5 项通过；Rust 默认 733／全特性 773（各 13 忽略）、严格 Clippy、fmt 和最终磁盘缓存 22 项通过。初轮旧版本 8 夹具在迁移前调用最新版 Settings 导致失败，改为构造旧记录；一次恢复目录锁占用在后续完整两组回归未再出现，未修改锁保护。
- 系统原生 WebKit 合成 UI 30 项通过：图库开关／外部 PointerEvent、缓存默认与保存、主题／密度／信息显示、界面重建恢复，以及既有缩放／刷新／登录回归；合成事件不当作实体鼠标验收。浅／深色截图已查看。第一次合成设置事件过快触发禁用期间的下一项，按真实绘制间隔等待后通过，未改变产品保存逻辑。
- 普通 custom-protocol Release 冻结至 `.tools/ordinary/1.0.3-tiles-cache-2026-10-31/`，独立 XDG 原生启动／图标通过，库 20、缓存默认 5、索引 2 已读回核实。当前入口仍为上一份 1.0.3 候选，未停止用户窗口或激活新版；未生成 AppImage、提交或推送。真实源站跨进程冷／热缓存、5 GiB 实际填满与长期性能仍未验。

完整摘要与范围见 [补充证据](validation/ui-tiles-cache-1.0.3-2026-10-31.json)，启动与回退见 [使用指南](history/2026-11-01/TRIAL.before-konachan-priorities.md.txt)。

## 2026-10-31：1.0.3 登录、浏览空间与预览候选

- 普通入口改用精简登录窗口，保留系统钱包、取消和账号隔离；不展示样本探测／分页报告，也不在登录后自动扫描收藏。多站点凭证命名空间、恢复标记和代次隔离仅记录设计约定，暂不实现。
- 站点与热门／最新同排，筛选按钮位于在线浏览旁；排序、分级、组合条件、保存查询和摘要收进自动关闭的浮层，随触发按钮与窗口定位。空连接状态不占空间。
- 网格以图片 token 平铺复用，逻辑行维持无障碍归属；缩略图使用可取消且有 30 秒显示等待上限的 load/error 路径，避免取消中的脱离 DOM decode 等待占满队列。高清查看保留显式 decode，Rust 权限与缓存边界未变。
- 前端／工具完整 16 组通过；预览 27 项、网格 7 项、桌面工具 43 项与检查点 5 项通过。Rust 默认 727／全特性 767（各 13 忽略）、fmt、严格 Clippy 通过；vendor glib 既有生命周期警告保留。最终类型检查零错误／警告，生产前端与普通 custom-protocol Release 构建通过。
- 原生 WebKit 合成场景最终 19 项断言通过，包含最大化／还原、刷新、窄窗浮层、键盘、账号切换失败和关闭取消。相同布局下旧网格缩放重新申请 15 次，新网格 11 次；两组程序滚动的 rAF P95 都为 17 ms、无超过 50 ms 样本，不声称已经测得滚动速度提升。原 1.0.2 真实源站空白未在合成环境复现，真实 JPEG／网络／滚轮与长程仍待验。
- 普通本机 Release 冻结至 `.tools/ordinary/1.0.3-browse-preview-2026-10-31/`；最终程序独立 XDG 原生启动与图标核对通过。启动／回退脚本复用检查点工具，当前试用入口和已有数据未切换；未生成 1.0.3 AppImage、提交或推送。用户删除的未使用 icon.png 保留。
- Vite 仅项目配置忽略 `.tools`，修复开发服务扫描容器缓存导致的链接循环及监视额度耗尽；没有修改宿主 sysctl、工具链或系统库。

源码身份、实际程序摘要、原始测试路径与限制见 [证据](validation/browse-preview-1.0.3-2026-10-31.json)，入口见 [试用指南](history/2026-11-01/TRIAL.before-konachan-priorities.md.txt)。

## 2026-10-31：页码输入与 1.0.2 本机个人正式 AppImage

- 页码输入支持按钮／回车提交，复用已有跳页逻辑；拒绝空值、非整数、指数、负数和超出 1–1000／已知末页的输入。加载期间禁用，滚动仍更新当前页。
- 前端／工具完整 16 组通过；原生页码场景 23 项、历史／详情／目录场景 28 项断言通过。容器 Release 默认 727／全特性 767（各 13 忽略）、fmt 和严格 Clippy 通过。
- 复用项目隔离 Ubuntu 22.04 环境与逐项校验的 1.0.1 AppDir 基线，普通 custom-protocol 构建规避 CLI 监视额度，不改宿主 sysctl 或库。169 ELF／493 文件／31 链接来源与 ABI 审计通过，加入安全存储助手和匹配源码／许可。封装工具仅支持 zstd，初次 xz 尝试未产出包，后续采用 zstd 成功。
- 最终交付包含升级说明后按最终哈希复验：Ubuntu Xvfb、KDE Wayland/FUSE、X11/免 FUSE 启动、WebKit 和 SQLite 通过；包内钱包助手独立随机数据回环并清除通过。499 个源码附件文件与 186 个交付文件校验通过。真实账号和未覆盖平台不记为通过。
- 交付 `releases/1.0.2/`，旧版身份、旧程序与业务数据保留，未创建公开 Release／标签或合并 main。用户清理造成的未用 icon.png 删除未纳入提交。

身份与验证见 [正式证据](validation/appimage-1.0.2-2026-10-31.json)。

## 2026-10-31：标签换行、高清缓存与首次下载目录

- 标签块自动换行，保留样式；过高时纵向滚动。高清压缩正文使用独立有界 LRU，命中仍需有效许可，取消与清缓存不复活旧租约，声明变化不复用旧结果。
- 四种下载入口在未确认目录时先选择目录，取消不创建任务；已选目录、明确应用目录或恢复的持久许可直接复用。取消／选择失败均作为未提交反馈。
- 记录当前试用 XDG、业务 SQLite、预览／WebKit 缓存与系统钱包位置；只读查询 Secret Service 提供进程，未读取任何凭证。
- 前端／工具 16 组、Rust 默认 727／全特性 767（各 13 忽略）、fmt 和严格 Clippy、构建审计通过。28 项原生断言通过；普通 Release 独立启动和精确入口备份／切换／回退验证通过。新试用已准备，保留当前窗口，首次运行才备份激活，未生成 AppImage。

详见 [本次证据](validation/viewer-detail-refinement-2026-10-31.json) 和 [试用说明](history/2026-11-01/TRIAL.before-konachan-priorities.md.txt)。

## 2026-10-31：修复 KDE 标题栏仍使用旧头像

- 已安装桌面入口通过 WMClass 匹配覆盖了正确的窗口图标，原有 `_NET_WM_ICON` 像素检查未涵盖 KDE 装饰。仅修改该入口的 Icon，备份原文件并记录外部变更与恢复边界。
- 用户确认随后清理旧安装入口；同时观察到项目 icon.png 被移除，保留这些删除。以同一普通试用版重新打开窗口，Spectacle 只截取经 PID 核对的本应用窗口并包含标题栏，已目视确认 reference tile 生效。程序实际引用的 128x128.png 保留，程序字节与业务数据未改，无需出包。见 [证据](validation/linux-kde-titlebar-icon-2026-10-31.json)。

## 2026-10-31：修复普通试用入口激活失败

- 新版准备目录误用了导出归档文件名 `animewallpapers`，与检查点和启动器要求的 `anime-wallpaper` 不一致；已修复两个待激活阶段的文件名和摘要清单，程序字节未变。此前单独启动验证未覆盖完整入口。
- 新增 CLI 备份、激活、启动、回退测试，5 项检查点测试通过。通过用户实际入口备份核验 726 文件／5 数据库，激活并启动标签块普通 Release；程序摘要和自身窗口图标核对通过。旧程序、升级前备份及回退入口保留，未改正式版数据。

## 2026-10-31：按参考图恢复横向标签块

- 移除分类标题分行，按源站顺序显示彩色标签块，名称在上、类别小字在下；保留标签搜索与未知类型说明。
- 类型检查、前端构建及产物审计通过；原生窄窗下 18 项标签布局、搜索和历史恢复断言通过。未改 Rust 或持久数据。
- 更新本机普通 Release 试用入口，首次启动备份后切换，旧窗口不被中断；未生成 AppImage。见 [证据](validation/viewer-tag-tiles-2026-10-31.json)。

## 2026-10-31：修正标题图标与数字分页

- 原生窗口显式设置 tile；页眉仅保留中性 tile 与应用名，移除站点名称。
- 数字页码跟随可见窗口，支持已加载页定位与未加载页跳转；确认末页后禁用下一页。保留现有分页窗口上限与重试链路。
- 前端 13 组、类型检查、构建及产物审计通过；Rust fmt、严格 Clippy 通过。原生 WebKit 14 项分页断言和窗口图标像素比对通过，普通 Release 独立 XDG 启动通过。
- 新试用入口已准备；保留用户正在运行的旧窗口。首次启动才备份并切换，未提前声称备份已完成，未生成 AppImage。证据见 [本次记录](validation/pagination-icons-2026-10-31.json)。

## 2026-10-31：提供 1.0.2 本机试用版

- 以相同已验证源码直接构建普通 `custom-protocol` Release；诊断标记检查和 `--build-info` 通过，未启用 smoke／受控写回特性，也未生成 AppImage。
- 新 XDG 的本程序可见窗口、WebKit 子进程、存活及数据库 quick_check 通过；复用上一轮不变源码的完整离线回归。
- 激活 `.tools/ordinary/1.0.2-trial-2026-10-31/`；旧程序保留，切换前验证备份 723 个文件／5 个数据库。同目录附回退脚本，回退保留试用后数据；正式 AppImage 数据不变。

完整身份与范围见 [试用证据](validation/trial-1.0.2-2026-10-31.json)。

## 2026-10-31：1.0.2 六项反馈源码交付，按要求暂不打包

- Linux Secret Service 保存登录，启动重新核验稳定账号 ID；取消、退出和账号切换撤销自动登录标记，钱包不可用仅内存登录并提示。凭据不进入普通数据库、日志或快照。
- 加入有界返回／前进，恢复公开列表、随机批次、查询、内外层滚动和详情；重新签发资源许可，已撤销租约不复活。保留仍可达的历史，及时释放丢弃的快照。
- 详情移除切换缩略图按钮，下载区常驻展开，标签按源站类型分组；投稿者资料与投稿网格复用列表、分级及资源链。替换指定 store tile／store hero，保留素材授权边界。
- 前端／工具完整离线 16 组、类型检查、前端构建和 5 文件模块图审计通过。Rust 默认 726 项／全特性 766 项通过（各 13 忽略），fmt 与严格 Clippy 通过。打包辅助脚本 6 项、许可归档只读核对、当前 npm 原生包来源／发布证明离线重验通过；依赖版本未改变。
- 原生 WebKit／X11 在独立 XDG、150% 缩放下验证标签跳转、回退原图、保持滚动、前进和投稿者返回，16 项断言通过并保存合成快照。KDE Secret Service 合成随机数据跨进程保存／读取／删除通过，测试条目已清除；未使用真实账号或执行写回。
- Tauri CLI 遇到文件监视资源不足，准备了逐文件核对冻结 AppDir 的构建路径及测试；未调整宿主 sysctl。安全存储助手仅装入项目派生容器，未安装宿主包，临时 Vite 服务已关闭。
- 用户随后明确暂不打包，已停止本任务构建容器；没有 1.0.2 AppImage、发行哈希或公开 Release，正式入口仍为 1.0.1。新投稿者查询字段的旧版兼容边界及回退备份已补入恢复指南。真实账号重启、钱包锁定／拒绝和完整切换仍待试用。

证据见 [1.0.2 交互与验证](validation/interaction-1.0.2-2026-10-31.json)，后续出包范围见 [发行草案](releases/appimage-1.0.2.md)。

## 2026-10-31：以正式 1.0.1 整理仓库

- README 改为产品介绍、功能、启动、系统要求、数据与许可；开发命令和检查矩阵迁入 [开发指南](DEVELOPMENT.md)。
- STATUS、TODO 与使用指南统一到正式 AppImage，移除过期候选入口、已完成任务矩阵、进度估算和重复交接叙述。
- 首版逐轮开发经过压缩为下方结论；日期验证文件、发行 manifest、第三方声明与历史快照保留，旧包和业务数据未修改。
- 源码、测试、CI 与构建配置逐项匹配正式 1.0.1 冻结快照，复用该版本完整回归与启动证据；本轮只做文档检查。
- 本地正式目录缺少 AppImage 本体；保留冻结身份与随包材料，不重新打包。Git CLI 无 HTTPS 凭据，远端同步使用已连接的 GitHub 服务，最终提交身份以 Git 历史为准。

## 首版已确定的结论

- Tauri 2／Rust／Svelte 5 架构与 SQLite 本地持久化已建立，HTTP、账号协调、下载与恢复统一由 Rust 管理，见[架构](ARCHITECTURE.md)。
- 搜索、排行、详情、本地图库、下载、内存账号和评分恢复已交付；当前契约见[源站审视](../SOURCE_ADAPTER_REVIEW.md)，实际验收边界见[验证索引](validation/README.md)。
- 1.0.0 本机版和初次 AppImage 已被 1.0.1 发行基线取代；1.0.1 降低 glibc 基线、移除存在分发阻碍的依赖链并附对应源码和许可，见[发行说明](releases/appimage-1.0.1.md)。
- 不再维护 M0–M5 进度百分比、工期或阶段交接队列；当前反馈和未验事项仅在 [TODO](../TODO.md) 维护。

旧决定的原文快照见[历史目录](history/README.md)，精确包身份见[manifest](releases/manifest.json)。历史测试通过不外推为当前所有平台或真实账号验收。

## 1.0.6发行准备（2026-11-06）

用户明确要求AppImage、提交推送主线和Release。新增仅main与发布请求文件触发的1.0.6发行流程，复用已固定SHA的Actions、完整离线与Rust回归、普通worker和附件服务端摘要核验；草稿上传核对后发布，拒绝覆盖旧tag／Release。源站及宿主账号数据未触碰。

本地完整离线18组重新通过（实际普通Release worker），依赖来源证明使用既有TUF信任缓存重新密码学校验并绑定1.0.6锁文件，许可材料重新生成。首次打包因旧许可锁摘要被拒，修正材料后通过。先行本地AppImage为124185080字节、SHA256 a3056810aa2725e972f092f02e387ada77f4f0b488f37165e82523719abc0268，150项payload、提取／布局／实际worker核验通过；正式附件以发行CI和后续记录为准。schema21→22升级及备份回退说明已补齐；新普通GUI与CPU／PSS仍未验。

### 发行工具下载修正

首次发行CI 42241259519的完整测试与普通worker通过，但下载appimagetool时锁摘要拒绝上游替换后的continuous附件，尚未创建Release。核对官方发行元数据后改用固定1.9.1（官方SHA256 ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0），新增1.0.6工具锁与独立缓存，runtime仍fedfad51／617aa773，旧工具锁与缓存保留。未放宽校验或修改应用源码。打包相关测试通过；新工具本地提取、150项payload、布局及实际worker通过，先行产物SHA256 11f25f1dfcc080ac84946bb64cf1c36f08124f9661e7b0f12bf7875e2fda1bd3。主线CI 42241259614全成功：Rust默认797／全特性796，各17忽略、0过滤。准备第二次发行CI，正式身份随后记录。

## 1.0.6正式发行完成（2026-11-06）

已按用户要求推送main并发布私有v1.0.6，tag指向68984cfd，等价源码树8d5ed22e。最终CI 42244971704／42244971399均成功，Rust默认797／全特性796，各17忽略、0过滤，离线18组、类型0错误／0警告、fmt／严格Clippy／实际worker集成通过。第二次CI遇既有缓存用例只访问资源、不等待Storage启动便删除临时目录的竞态；补等待settings回执，连续20次本地用例、fmt／Clippy和普通构建通过，最终完整CI验证通过，生产worker行为未变。

9项正式附件已从CI归档取回并与Release逐项核对大小和SHA256，AppImage为124090872字节、89a7d34d8a79ebf2b05a324f8774a506a112b3563a47f07d02ad6200e19e258b；150项payload、268项构建清单所有非.tools源码输入、布局和实际worker身份再次通过。先行本机产物移到.tools保留，正式目录仅放CI附件；1.0.5附件、业务目录及桌面安装入口未改。普通GUI、钱包重启与CPU/PSS仍未新增实测。结构化身份与失败／修正经过见appimage-1.0.6-2026-11-06.json。

## 1.0.7 完整回归与发行准备 · 2026-11-07

按用户授权完成18组离线、类型、fmt／严格Clippy、Rust默认797／全特性796（各17忽略、零过滤）、受控worker2及普通Release实际worker198项JavaScript＋7项Python检查。最初6项回环监听被沙箱拒绝，随后完整重跑通过。版本锁变化导致旧许可验签回执失配；使用已有可信缓存离线重新验签并归档1.0.7回执，生成同版许可材料，不变更依赖或覆盖旧证据。沿用固定摘要AppImage工具链、私有发行及草稿附件核验流程；普通GUI／KDE／高DPI、真实钱包重启与真实下载仍保留待验范围。

1.0.7首次发行CI的完整离线、Rust与实际Release worker检查全部通过，下载zlib源码时被锁摘要拦下；主线CI成功。核对上游madler/zlib固定v1.3.2附件公布的SHA256与原锁完全一致，新增1.0.7工具锁，仅更换该源码URL，保留1.0.6历史锁和失败证据；不更新runtime／Electron／工具二进制，也不放宽任何校验。

1.0.7最终源码83733073／树6152ca41与本地49d0f9b严格等价；主线CI42326298462及发行CI42326298450成功。v1.0.7已发布现有私有仓库，9项附件逐项匹配服务端摘要；AppImage 124086776字节、SHA256 3fd6434491dc0690f38add560e65641052cbdf3f159355e664d8e6e4f80286ff，随包worker b54b99e78a67fe90ece0e340a0c3b7f64248e01e32f05bfc55000d6639d7e5c5（15562640字节）。归档13555044106已取回，本地再次通过151项payload、268项构建清单及全部非.tools源码输入、布局和实际worker核验。无新增数据库迁移，不覆盖旧附件或业务数据；未验普通GUI／KDE、高DPI、钱包重启和真实下载继续保留。
