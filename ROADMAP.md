# 版本路标

更新：2026-12-27。当前架构已稳定为 **Electron 主界面＋双站 API（Konachan 同 Session 隔离流）＋Rust 业务核心／SQLite（schema 23）**，仓库已公开可见（自有代码保留所有版权，All Rights Reserved）。当前交付与验证边界统一见[STATUS](STATUS.md)，后续反馈与待办统一见[TODO](TODO.md#当前待办)。

## 已完成主线与当前阶段

1.0.4–1.0.18 已完成统一桌面框架迁移、旧 Tauri／WebKit／DOM 业务链路退役、双站日常浏览／搜索／看图／下载／系统凭据登录与评分写回、Konachan 加密持久会话与静默免重复验证、拟物主题与高刷交互修复、全仓审查加固去冗余，以及 **Linux AppImage + Windows x86_64 单文件便携 EXE** 双平台共核发布，进入**按日常试用反馈定向迭代**阶段。

| 方向 | 已建立的范围与边界 |
| --- | --- |
| 统一桌面框架 | Electron 承担本地 Svelte 5 主界面、窗口、Konachan 授权会话与受限 API／JPEG 传输；Rust 管理模型、校验、SQLite、图片资源、下载、账号协调与快照。Tauri／WebKit 应用链路已退役 |
| 双站 API 能力 | Yande.re 走 Rust API；Konachan 验证后走同 Session 隔离 API。搜索、排行、随机、补全、详情、账号与评分全部走 API，无业务 HTML／DOM 回退 |
| 账号与恢复 | 两站独立，支持系统凭据库（Linux Secret Service／Windows Credential Manager）保存凭据、重启身份核对与手动恢复；Konachan 浏览器 Session 通过加密门控（Linux `v11` 真密钥环／Windows DPAPI `v10` 或 App-Bound `v20`）时启用受控持久 Profile 并静默预热，弱后端自动退回内存；显式退出撤权并清除本站自动恢复，不清另一站及本地数据 |
| 本地与下载 | 虚拟网格、我的标签、本地收藏（导入导出）、历史、共用磁盘缓存、逐版本不覆盖下载、记录自动淘汰及数据库快照／恢复副本 |
| 当前支持环境 | Linux x86_64（CachyOS／KDE AppImage，已实机验收）与 Windows x86_64（单文件免安装便携 EXE，基于同一 Electron + Svelte 5 + Rust 核心与极薄平台适配层，CI 全测通过、待 W4 实机 GUI 验收） |

功能取舍见[需求决定](REFERENCE_REQUIREMENTS.md#当前双站api架构决定2026-11-03)，架构边界见[目标架构](docs/ARCHITECTURE.md#统一electron架构与剩余目标)。

## 后续推进约定

- **反馈驱动**：只处理明确需求、可复现缺陷与必要恢复路径，不自动重启历史阶段任务或无需求重写模块。
- **不变量优先**：保持账号／站点隔离、未知写回先只读核验、文件不覆盖提交、版本化迁移与数据兼容；不以“优化”放松有界资源保护。
- **长期后移项**：macOS、GNOME、自动设置桌面壁纸、更多图片格式、官网投稿／管理、长期压力／掉电测试与商业代码签名，均待明确需求后再立项与定验收；故障恢复专项仍按 2026-11-05 决定随正式使用反馈跟进。
