# 当前状态

更新：2026-11-27。本页仅维护当前正式交付、源码基线与已确认的验证边界；操作步骤见[使用指南](docs/TRIAL.md)，待办与后续反馈处理见[TODO](TODO.md)。

## 1.0.13 正式发行（2026-11-22）

- **发布入口**：[v1.0.13](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.13)（私有仓库 Latest），标签指向 `f428a32`，与开发分支 `codex/1.0.13` 发行提交源码树一致；Linux CI 与[发行工作流](https://github.com/ChasYuan/animewallpaper/actions/runs/45022237497)均通过。
- **程序身份**：`releases/1.0.13/` 已取回并逐项核对 9 个附件。AppImage 为 124,418,552 字节，SHA-256 `acfefd09abbc80072cef24eb2419421a0ac8f286d5a1f38f6f4fb687fec5ac0e`；随包 Electron 43.8.6，worker 为 **2011d22b**，SQLite schema 22。
- **验证边界**：已核对源码输入、随包文件清单与实际 worker 身份，并在 CachyOS／Wayland 独立数据目录以免 FUSE 方式两次启动并正常关窗；深浅主题、窄窗与键盘交互已以本地合成数据在 Electron 核对。受环境 FUSE 挂载限制，本版正式包的真实账号重启与 4K 高刷新率主观手感待日常试用。详情见[发行记录](docs/validation/appimage-1.0.13-2026-11-22.json)与[发行说明](docs/releases/appimage-1.0.13.md)。

## 本机源码与回退基线

- **1.0.14 待发源码基线**：分支 `codex/1.0.14` 已完成体验优化、冗余清理、文档精简、1.0.14 清单／许可刷新与全套离线／Rust／1.0.13 升级回归和 AppImage 打包预检（待推送 GitHub `main` 由 CI 正式发布 v1.0.14）；使用独立目录 `.tools/electron-d1/`。
- **上一正式回退包**：**1.0.12**（`releases/1.0.12/`，124,414,456 字节，SHA-256 `2aa92d98ac9c39a361b172473818e56ddd6fb121e9667567931f1baafa52f3fa`，worker **8256c30d**，与 1.0.13／1.0.14 共用 schema 22）。2026-11-18 用户已在 1.0.12 源码版确认双站记住登录恢复、4K／约 160 Hz 滚轮与翻页、详情连续切图与预取、评分超时的核验补交及日常升级回退，性能采样见[本机审查记录](docs/validation/performance-login-1.0.12-2026-11-18.md)。

## 现行架构与验证边界

| 范围 | 当前事实 |
| --- | --- |
| 统一架构 | Electron＋原 Svelte 5＋Rust 业务核心／SQLite（schema 22）；旧 Tauri 外壳、WebKit／GTK／DOM 业务解析与专属 smoke 入口已退役。Electron 自身仍依赖 `native-requirements.txt` 所列桌面库 |
| 双站浏览 | Yande.re 走 Rust API；Konachan 走同 Session 隔离世界受限流式 API（列表、详情／重开、补全、标签类型、公开投稿者与 20 MiB 专用 JPEG），遇挑战自动弹出官网验证窗口并支持验证后刷新，不回退 DOM |
| 账号与写回 | 双站账号独立，支持系统钱包（Secret Service／`secret-tool`）保存凭据、重启重认证与手动恢复，浏览器 Session 仅内存；详情星级 0–3 直接提交并经权威回读确认，3 星对应源站收藏，与本地收藏独立 |
| 本地与下载 | 虚拟网格、发现列表 5 分钟复用、我的标签、本地收藏（导入导出）、搜索／查看历史、1–100 GiB 共用磁盘缓存、逐版本不覆盖下载、记录自动淘汰及数据库快照／恢复副本 |
| 接受的未测边界 | 故障恢复专项已按用户决定后移至正式使用反馈；旧 5 分钟采样仅作原程序历史基线，不外推新运行时；许可证按当前锁离线生成（[依赖清单](docs/DEPENDENCY_LICENSES.md)），私有使用范围不变 |

## 历史发行与证据追溯

1.0.4–1.0.12 的逐版变化见[更新记录](CHANGELOG.md)，历次发行与实测 JSON 见[验证索引](docs/validation/README.md)，开发经过见[维护日志](docs/DEVELOPMENT_LOG.md)。更早的候选身份与整理前全文可通过 Git 提交 `2e77f0f` 及[文档历史快照](docs/history/README.md)追溯，本页不再堆叠历史候选。
