# 当前状态

更新：2026-12-27。本页仅维护当前正式交付、源码基线与已确认的验证边界；操作步骤见[使用指南](docs/TRIAL.md)，待办与后续反馈处理见[TODO](TODO.md)。

## 1.0.17 正式发布与本机基线（2026-12-27）

- **当前正式交付（1.0.17）**：分支 `codex/1.0.17-hardening` 基于 1.0.16（`66ffbdc`）完成全仓深度审查整改并合入 `main`、推送触发 GitHub Actions `Publish AppImage Release` 正式发布 **v1.0.17**。涵盖并发/协议/启动完整性（API/JPEG 共享 4 槽与 30s 回收、`worker.cjs` 队列拆分、`frame-api`/`frame-jpeg` 3s 有界中止、`lookup-*` 24 槽、收藏查看器 24 图滑动窗口、标签/投稿者大小写不敏感匹配、`immutable=1` 核心表预检与退出 `Action::Shutdown` + `wal_checkpoint(TRUNCATE)`）、Electron 安全与 Konachan 会话恢复（危险开关屏蔽、`preview://` 正则收紧、退出先关网页窗再刷盘、区分 `'session_reset'`、挑战暂停、内存升级持久 `v11` 重建窗口、紧凑模式保留手动恢复）、Rust 下载/零拷贝缓存/存储（拉取前预检、`image::Limits`、校验/刷盘前置、`Arc<[u8]>` 零拷贝、租约 512、去同步阻塞与锁内 I/O、`Immediate` 写事务与索引查询拆分、投票缓存与双站随机翻页校验）、Svelte 5 4K 体验（最高 16× 动态缩放、投票在途防护、高清晰度回退、预览队列 512 与 `urgent` 淘汰、追加态交互保留与滚轮合并、元语法大小写与 `width:>0` 修复、导航/轮询/CSS 级联修复），以及移除 HTTP Range 原型、死远程收藏镜像扫描、`SyncHistory` 清理链与 7 条生产诊断探针命令（净精简约 6,600 行）并对齐 CI 只读许可证核对、Releases 分页与安全快照恢复。同步升级 5 份 1.0.17 版本清单、离线 Sigstore 验签回执、216 条许可证归档与发行材料；本机通过 18 组完整离线回归（`svelte-check` 0 errors / 0 warnings）、Rust fmt／严格 Clippy／默认与全特性 667 项单测、Release worker（**d9c79f18**，15,157,976 字节）86 项桌面管道与 `1.0.13 → 1.0.17`（schema 22 → 23）／`1.0.16 → 1.0.17`（schema 23 → 23）双升级回归，以及本地 `releases/1.0.17/` AppImage 封装与 8 项 `SHA256SUMS` 自检（124,021,240 字节，SHA-256 `2344e1941adbbaf06096179fb6b623bbf8a72912f1012d0e5e7a5c0d13eab975`）。可见桌面 GUI 与真实在线源站实测仍留待用户发布后日常试用验收。
- **跨平台开发分支（`codex/windows-port`，未合并）**：基于 `1.0.17`（`feaab8e`）完成 W1（Rust 跨平台文件/凭据/打开/看门狗/Windows 非法文件名清洗）、W2（`desktop/platform.cjs` 宿主薄适配与 Windows DPAPI `v10`/App-Bound `v20` 会话门控）与 W3（`scripts/package_windows.py` 免安装便携 ZIP 打包与 `ubuntu-24.04`＋`windows-2022` 双平台 CI/发布流）。本机 Linux 回归全绿；Windows 原生编译、worker 集成测试与 W4 Windows 实机 GUI 验收尚待推送后由 `windows-2022` CI 与实机完成。
- **上一验证回退基线**：**1.0.16**（`releases/1.0.16/`，124,344,824 字节，SHA-256 `6e15dcfe8e8ab2ae32277c0a47b0209eb9e53365437c538115f0a69085ab844b`，worker **63163411**，SQLite schema 23）、**1.0.15**（`releases/1.0.15/`，124,590,584 字节，SHA-256 `7e2388997e4365556632e9778cd36688d5b306b6376fb5d8f2be475a16844223`，worker **11ad8bc8**，SQLite schema 23；与 1.0.17 完全同 schema，可直接正常退出回退）与 **1.0.13**（`releases/1.0.13/`，124,418,552 字节，SHA-256 `acfefd09abbc80072cef24eb2419421a0ac8f286d5a1f38f6f4fb687fec5ac0e`，worker **2011d22b**，SQLite schema 22；[v1.0.13](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.13)）。**从 schema 23 回退至 1.0.14 及更早版本需使用升级前快照或完整目录备份。**
- **历史实机确认基线**：1.0.12（`releases/1.0.12/`，SHA-256 `2aa92d98ac9c39a361b172473818e56ddd6fb121e9667567931f1baafa52f3fa`，worker **8256c30d**）已完成双站记住登录恢复、4K／约 160 Hz 滚轮与翻页、详情切图预取及评分补交确认；Konachan 加密持久会话与跨进程静默免重复验证已于 2026-12-08 在本机 CachyOS／KDE 实机确认通过；1.0.15–1.0.17 正式 AppImage 发布后以日常试用验收为主。

## 现行架构与验证边界

| 范围 | 当前事实 |
| --- | --- |
| 统一架构 | Electron 43.8.6（启用 Cookie 加密）＋原 Svelte 5＋Rust 业务核心／SQLite（**schema 23**）；旧 Tauri 外壳、WebKit／GTK／DOM 业务解析与专属 smoke 入口已退役。Electron 自身仍依赖 `native-requirements.txt` 所列桌面库 |
| 双站浏览 | Yande.re 走 Rust API；Konachan 走同 Session 隔离世界受限流式 API（列表、详情／重开、补全、标签类型、公开投稿者与 20 MiB 专用 JPEG），通过 `v11` 真密钥环加密门控时保留受控持久 Session 并于重启静默预热，仅遇挑战才弹验证窗，不回退 DOM |
| 账号与写回 | 双站账号独立，支持系统钱包（Secret Service／`secret-tool`）保存凭据、重启重认证与手动恢复；Yande.re 登录单次 `/user/check.json`（支持 0 收藏账号）；详情星级 0–3 直接提交并经权威回读确认（单图观测 Yande.re 1–2 次、Konachan 4 次），3 星对应源站收藏，与本地收藏独立；详情内联同步按钮处理未决核验与单次补交 |
| 本地与下载 | 虚拟网格、发现列表 5 分钟复用、我的标签、本地收藏（导入导出）、搜索／查看历史、1–100 GiB 共用磁盘缓存（>16 MiB 不中毒索引）、>4 MiB 大图流式落盘不覆盖下载、记录自动淘汰及数据库快照／恢复副本 |
| 接受的未测边界 | 故障恢复专项已按用户决定后移至正式使用反馈；旧 5 分钟采样仅作原程序历史基线，不外推新运行时；许可证按当前锁离线生成（[依赖清单](docs/DEPENDENCY_LICENSES.md)），私有使用范围不变 |

## 历史发行与证据追溯

1.0.4–1.0.12 的逐版变化见[更新记录](CHANGELOG.md)，历次发行与实测 JSON 见[验证索引](docs/validation/README.md)，开发经过见[维护日志](docs/DEVELOPMENT_LOG.md)。更早的候选身份与整理前全文可通过 Git 提交 `2e77f0f` 及[文档历史快照](docs/history/README.md)追溯，本页不再堆叠历史候选。
