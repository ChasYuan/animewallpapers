# 当前状态

更新：2026-12-27。本页仅维护当前正式交付、源码基线与已确认的验证边界；操作步骤见[使用指南](docs/TRIAL.md)，待办与后续反馈处理见[TODO](TODO.md)。

## 1.0.18 跨平台发布（2026-12-27）

- **当前正式交付（1.0.18，Linux AppImage + Windows Portable EXE）**：基于 1.0.17 Linux 基线（`feaab8e`）合入 `codex/windows-port`，经 GitHub Actions `Publish Cross-Platform Release` 统一构建并发布 **v1.0.18**（不在本机打包）。以最小跨平台适配层（`backend/src/platform/*` + `desktop/platform.cjs`）在 Linux 与 Windows 复用同一套 Svelte 5／Electron 43.8.6／Rust 业务核心与 SQLite **schema 23**；Windows 提供单文件免安装便携版 `animewallpapers-1.0.18-win32-x64-portable.exe`（原生 Rust 引导壳 + 图标/manifest 嵌入 + zlib/SHA-256 首次释放与二次秒开缓存，数据位于 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\`，运行时缓存隔离于 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.portable-runtime\`）。双平台 CI 覆盖前端 18 组离线回归、Rust fmt/严格 Clippy/默认及全特性单测、真实双平台 `desktop-worker` 集成、Linux `1.0.17 → 1.0.18` 升级回归与 Windows 便携 EXE 端到端自解压缓存核验；**Windows 真实桌面 GUI（W4）与 Linux 日常 GUI 验收留待发布后实机试用确认**。
- **上一验证回退基线**：**1.0.17**（[v1.0.17](https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.17)，Linux AppImage SHA-256 `3a3995258215dcf8e709747dabde8f137bed5ef073e0695c1c63318cbe7d7e41`，SQLite schema 23）、**1.0.16**（`releases/1.0.16/`，SQLite schema 23）、**1.0.15**（`releases/1.0.15/`，SQLite schema 23；1.0.15–1.0.18 同 schema，Linux 侧正常退出即可直接回退）与 **1.0.13**（[v1.0.13](https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.13)，SQLite schema 22）。**从 schema 23 回退至 1.0.14 及更早版本需使用升级前快照或完整目录备份。**
- **历史实机确认基线**：1.0.12（`releases/1.0.12/`，SHA-256 `2aa92d98ac9c39a361b172473818e56ddd6fb121e9667567931f1baafa52f3fa`，worker **8256c30d**）已完成双站记住登录恢复、4K／约 160 Hz 滚轮与翻页、详情切图预取及评分补交确认；Konachan 加密持久会话与跨进程静默免重复验证已于 2026-12-08 在 CachyOS／KDE 实机确认通过；1.0.15–1.0.17 正式 AppImage 发布后以日常试用验收为主。

## 现行架构与验证边界

| 范围 | 当前事实 |
| --- | --- |
| 统一架构 | Electron 43.8.6（启用 Cookie 加密）＋原 Svelte 5＋Rust 业务核心／SQLite（**schema 23**）；旧 Tauri 外壳、WebKit／GTK／DOM 业务解析与专属 smoke 入口已退役。Electron 自身仍依赖 `native-requirements.txt` 所列桌面库 |
| 双站浏览 | Yande.re 走 Rust API；Konachan 走同 Session 隔离世界受限流式 API（列表、详情／重开、补全、标签类型、公开投稿者与 20 MiB 专用 JPEG），通过加密门控（Linux `v11` 真密钥环／Windows DPAPI `v10` 或 App-Bound `v20`）时保留受控持久 Session 并于重启静默预热，仅遇挑战才弹验证窗，不回退 DOM |
| 账号与写回 | 双站账号独立，支持系统凭据库（Linux Secret Service／`secret-tool`、Windows Credential Manager）保存凭据、重启重认证与手动恢复；Yande.re 登录单次 `/user/check.json`（支持 0 收藏账号）；详情星级 0–3 直接提交并经权威回读确认（单图观测 Yande.re 1–2 次、Konachan 4 次），3 星对应源站收藏，与本地收藏独立；详情内联同步按钮处理未决核验与单次补交 |
| 本地与下载 | 虚拟网格、发现列表 5 分钟复用、我的标签、本地收藏（导入导出）、搜索／查看历史、1–100 GiB 共用磁盘缓存（>16 MiB 不中毒索引）、>4 MiB 大图流式落盘不覆盖下载、记录自动淘汰及数据库快照／恢复副本 |
| 接受的未测边界 | 故障恢复专项已按用户决定后移至正式使用反馈；旧 5 分钟采样仅作原程序历史基线，不外推新运行时；许可证按当前锁离线生成（[依赖清单](docs/DEPENDENCY_LICENSES.md)），仓库公开可见、自有代码保留所有版权（All Rights Reserved） |

## 历史发行与证据追溯

1.0.4–1.0.12 的逐版变化见[更新记录](CHANGELOG.md)，历次发行与实测 JSON 见[验证索引](docs/validation/README.md)，开发经过见[维护日志](docs/DEVELOPMENT_LOG.md)。更早的候选身份与整理前全文可通过 Git 提交 `2e77f0f` 及[文档历史快照](docs/history/README.md)追溯，本页不再堆叠历史候选。
