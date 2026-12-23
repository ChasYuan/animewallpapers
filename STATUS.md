# 当前状态

更新：2026-12-23。本页仅维护当前正式交付、源码基线与已确认的验证边界；操作步骤见[使用指南](docs/TRIAL.md)，待办与后续反馈处理见[TODO](TODO.md)。

## 1.0.16 正式发布准备与本机基线（2026-12-23）

- **发行准备**：分支 `codex/review-hardening`（合并入 `main` 并推送将触发 GitHub Actions `Publish AppImage Release` 正式发布 **v1.0.16**）基于 v1.0.15 完成全仓代码、架构与设计审查整改：修复随机浏览契约、Konachan JPEG 取消偏移串行、分页追加代次竞争、关闭排空与 WAL 收尾、`verify_file` 竞态、下载 500+500 容量死锁、快照 512 MiB／1 GiB 预算对齐及多项前端状态/键盘边界缺陷；取消 Yande.re 登录强制 3 星收藏锚点（支持 0 收藏账号、登录 1 次请求）并将单图评分观测降至 Yande.re 1–2 次／Konachan 4 次；补齐同步队列终态冲突容量淘汰；下线 `AccountVote`/`SyncHistory`、`account-write` 特性、7 条零调用远程收藏镜像扫描命令、2 条死下载偏好命令与 63 条零引用文案，并将 `browser-role.cjs` 迁入 `desktop/`（净精简约 5,300 行）。同步刷新 1.0.16 版本清单、Sigstore 验签回执、216 个依赖许可清单与原文归档，本机通过全套 18 组离线回归、Rust fmt／严格 Clippy／默认与全特性 756 项单测、Release worker（**63163411**，16,385,800 字节）93 项桌面管道与 `1.0.13 → 1.0.16`（schema 22 → 23）／`1.0.15 → 1.0.16`（schema 23 → 23）双升级回归，以及本地 `releases/1.0.16/` AppImage 封装自检（124,344,824 字节，SHA-256 `6e15dcfe8e8ab2ae32277c0a47b0209eb9e53365437c538115f0a69085ab844b`）。
- **上一验证回退基线**：**1.0.15**（`releases/1.0.15/`，124,590,584 字节，SHA-256 `7e2388997e4365556632e9778cd36688d5b306b6376fb5d8f2be475a16844223`，worker **11ad8bc8**，SQLite schema 23；与 1.0.16 完全同 schema，可直接正常退出回退）与 **1.0.13**（`releases/1.0.13/`，124,418,552 字节，SHA-256 `acfefd09abbc80072cef24eb2419421a0ac8f286d5a1f38f6f4fb687fec5ac0e`，worker **2011d22b**，SQLite schema 22；[v1.0.13](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.13)）。**从 schema 23 回退至 1.0.14 及更早版本需使用升级前快照或完整目录备份。**
- **历史实机确认基线**：1.0.12（`releases/1.0.12/`，SHA-256 `2aa92d98ac9c39a361b172473818e56ddd6fb121e9667567931f1baafa52f3fa`，worker **8256c30d**）已完成双站记住登录恢复、4K／约 160 Hz 滚轮与翻页、详情切图预取及评分补交确认；Konachan 加密持久会话与跨进程静默免重复验证已于 2026-12-08 在本机 CachyOS／KDE 实机确认通过；1.0.15 正式 AppImage 发布后以日常试用验收为主。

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
