# animewallpapers 1.0.17 · Linux x86_64 AppImage

本版在 1.0.16 基础上完成全仓深度代码审查整改：全面加固跨进程并发、Electron 安全与 Konachan 会话恢复、Rust 零拷贝缓存与下载校验链路、4K 高刷大屏看图交互与前端状态边界，同时将全部诊断探针命令与 HTTP Range 遗留原型迁出生产构建（净精简约 6,600 行代码）。

## 主要变化

- **并发调度、协议背压与启动完整性**：
  - Electron 宿主网页 API 与 JPEG 反向流共享总并发 4 槽上限并引入 30s 超时取消回收（有界 `expired_rids`）；`worker.cjs` 拆分普通/控制队列并提前清理终态 `rid`，防止双向并发触发队列上限。
  - `frame-api.cjs` / `frame-jpeg.cjs` 补齐有界 3s 中止收尾与水位推进；Rust `lookup-*` 扩展为 24 槽独立并发池；收藏查看器支持 24 图滑动窗口。
  - 标签补全与投稿者匹配改为大小写不敏感并跳过非字面候选；SQLite `immutable=1` 启动预检补齐核心表结构校验；应用退出前执行显式 `Action::Shutdown` 与 `PRAGMA wal_checkpoint(TRUNCATE)`。
- **Electron 安全边界与 Konachan 会话恢复**：
  - 扩展危险命令行开关屏蔽（`inspect-port`、`js-flags`、`disable-web-security`、`host-resolver-rules`），收紧 `preview://` token 正则，退出前先关闭网页窗口再刷盘，移除高频图片块冗余清零拷贝，并将预览释放队列提升至 512。
  - 区分 `'session_reset'`（保留已记住登录）与凭证拒绝；优先校验 `prepared.kind` 并在挑战后同步暂停；内存会话升级持久 `v11` 时重建窗口；修复 `session-profiles.cjs` 临时检测失败缓存与内存清理；`KonachanAccess` 紧凑模式常驻手动恢复入口。
- **Rust 下载、零拷贝缓存与存储优化**：
  - 下载拉取前预检目录许可与目标文件，解码补齐 `image::Limits`，将完整性校验与 `sync_all()` 前置至 `FinishStaging`（保留 APNG 原图下载允许、查看器保持静态 PNG）。
  - 预览/高清租约上限提升至 512，主链路切换为 `Arc<[u8]>` 零拷贝流转；`HasSavedLogin` / `Release` 移除同步阻塞；`restore_via` 跨 I/O 释放状态锁并复核登录代次。
  - 全部写事务统一 `TransactionBehavior::Immediate`；拆分 `sync_page_with` 与 `download_tasks::Page` 查询以稳定命中索引；修正 `account_read` 投票缓存一致性、`.jpg`/`.jpeg` 统一识别、双站 `Sort::Random` 拒绝非首页翻页及 `.instance.lock` 瞬态竞争重试。
- **Svelte 5 与 4K 高刷大屏体验**：
  - 详情查看器动态计算最大缩放上限（最高 16×，支持 1:1 原像素查看），投票在途防护切图与关闭，修复清除评分按钮禁用态，高清晰度加载失败自动回退至已就绪变体。
  - 预览队列上限提升至 512 且 `urgent` 满队时淘汰队尾预取项；虚拟网格追加分页时保留卡片交互并合并滚轮监听；搜索元语法修复大小写与 `width:>0` 范围解析并与筛选面板双向合并；修复导航竞态、`<main inert>`、后台下载 3s 活动轮询、收藏非首页单删分页游标，以及窄屏设置面板与高对比度模式 CSS 级联覆盖。
- **去冗余、诊断迁出与 CI／工程对齐**：
  - 移除 HTTP Range 续传原型、死远程收藏镜像扫描及 `SyncHistory` 清理链（完整保留 SQLite schema 23 表结构、启动/同步钩子与快照统计），并将 7 条诊断探针命令迁出生产 `desktop-worker`。
  - 对齐 CI 离线只读许可证核对（避免构建期污染工作区）、GitHub Releases 分页查询、`snapshot_worktree.py` 跨 Python 版本安全恢复、`build_desktop.py` / `package_desktop.py`（`LC_ALL=C`）与 `tsconfig.json` 浏览器类型隔离。

## 启动与升级

将 AppImage 与 `SHA256SUMS` 下载到同一目录。升级前正常退出旧版，建议先在设置中创建数据库快照或备份完整数据目录及外部下载文件。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.17-x86_64.AppImage
./animewallpapers-1.0.17-x86_64.AppImage
```

无 FUSE 时可追加 `--appimage-extract-and-run`。包内提供启用 Cookie 加密的 Electron 43.8.6。系统库见附件 `native-requirements.txt`，记住登录与 Konachan 加密持久会话需要 Secret Service（如 `ksecretd`/`gnome-keyring`）和 `/usr/bin/secret-tool`。

**Schema 23 兼容与回退提示**：1.0.17 沿用数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/` 与 **SQLite schema 23**（与 **1.0.15／1.0.16** 完全兼容，可在 1.0.15／1.0.16 与 1.0.17 之间直接正常退出回退）。从 **1.0.6–1.0.14（schema 22）** 升级会自动迁移至 schema 23；如需回退至 1.0.14 及更早版本，请恢复升级前备份。详细步骤见附件 `UPGRADE_RECOVERY.md`，包体及 worker 身份见 `manifest.json`。
