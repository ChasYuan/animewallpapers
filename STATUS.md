# 当前状态

更新：2026-12-08。本页仅维护当前正式交付、源码基线与已确认的验证边界；操作步骤见[使用指南](docs/TRIAL.md)，待办与后续反馈处理见[TODO](TODO.md)。

## 1.0.15 正式发布候选与本机基线（2026-12-08）

- **发行准备**：分支 `codex/1.0.15`（合并入 `main` 触发 GitHub Actions `Publish AppImage Release` 正式发布 **v1.0.15**）完成 Konachan 加密持久会话与静默免重复验证、新拟物界面与动效精雕、全仓性能与高可用加固、4 项架构深改（启动预检 512 MiB／1 GiB + 干净库只读零拷贝、下载流式复验／退出取消／外置目录容量防死锁、**SQLite schema 23** 索引与 `view_history` 分页下推、单 `stdout-writer` 写线程与 >4 MiB 大图流式落盘 `.part`），并同步刷新 1.0.15 清单、Sigstore 验签回执、许可原文归档、全套离线／Rust／1.0.13 升级回归与本地 AppImage 自检。
- **上一验证回退基线**：**1.0.13**（`releases/1.0.13/`，124,418,552 字节，SHA-256 `acfefd09abbc80072cef24eb2419421a0ac8f286d5a1f38f6f4fb687fec5ac0e`，worker **2011d22b**，SQLite schema 22；[v1.0.13](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.13)）与 **1.0.14**（标签 `v1.0.14` 指向 `5d600fd`，schema 22）。**1.0.15 升级至 schema 23 后，回退旧版需使用升级前快照或完整目录备份。**
- **历史实机确认基线**：1.0.12（`releases/1.0.12/`，SHA-256 `2aa92d98ac9c39a361b172473818e56ddd6fb121e9667567931f1baafa52f3fa`，worker **8256c30d**）已完成双站记住登录恢复、4K／约 160 Hz 滚轮与翻页、详情切图预取及评分补交确认；Konachan 加密持久会话与跨进程静默免重复验证已于 2026-12-08 在本机 CachyOS／KDE 实机确认通过；1.0.15 正式 AppImage 发布后以日常试用验收为主。

## 现行架构与验证边界

| 范围 | 当前事实 |
| --- | --- |
| 统一架构 | Electron 43.8.6（启用 Cookie 加密）＋原 Svelte 5＋Rust 业务核心／SQLite（**schema 23**）；旧 Tauri 外壳、WebKit／GTK／DOM 业务解析与专属 smoke 入口已退役。Electron 自身仍依赖 `native-requirements.txt` 所列桌面库 |
| 双站浏览 | Yande.re 走 Rust API；Konachan 走同 Session 隔离世界受限流式 API（列表、详情／重开、补全、标签类型、公开投稿者与 20 MiB 专用 JPEG），通过 `v11` 真密钥环加密门控时保留受控持久 Session 并于重启静默预热，仅遇挑战才弹验证窗，不回退 DOM |
| 账号与写回 | 双站账号独立，支持系统钱包（Secret Service／`secret-tool`）保存凭据、重启重认证与手动恢复；详情星级 0–3 直接提交并经权威回读确认，3 星对应源站收藏，与本地收藏独立 |
| 本地与下载 | 虚拟网格、发现列表 5 分钟复用、我的标签、本地收藏（导入导出）、搜索／查看历史、1–100 GiB 共用磁盘缓存（>16 MiB 不中毒索引）、>4 MiB 大图流式落盘不覆盖下载、记录自动淘汰及数据库快照／恢复副本 |
| 接受的未测边界 | 故障恢复专项已按用户决定后移至正式使用反馈；旧 5 分钟采样仅作原程序历史基线，不外推新运行时；许可证按当前锁离线生成（[依赖清单](docs/DEPENDENCY_LICENSES.md)），私有使用范围不变 |

## 历史发行与证据追溯

1.0.4–1.0.12 的逐版变化见[更新记录](CHANGELOG.md)，历次发行与实测 JSON 见[验证索引](docs/validation/README.md)，开发经过见[维护日志](docs/DEVELOPMENT_LOG.md)。更早的候选身份与整理前全文可通过 Git 提交 `2e77f0f` 及[文档历史快照](docs/history/README.md)追溯，本页不再堆叠历史候选。
