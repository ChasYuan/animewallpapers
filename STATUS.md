# 当前状态

更新：2026-10-31。仓库以正式 **1.0.1 Linux x86_64 AppImage** 为基线；使用与启动见 [README](README.md)，发行契约见 [1.0.1 说明](docs/releases/appimage-1.0.1.md)。

## 发行身份

- 文件：`animewallpapers-1.0.1-x86_64.AppImage`，85,539,320 字节。
- SHA-256：`093a195db7462ae1e28fc6fd0550e3398afae3e32c999c66738acbb10c924cef`。
- 隔离 Ubuntu 22.04 构建，要求 GLIBC 2.35／GLIBCXX 3.4.30；移除 TinySPARQL／Tracker 和未使用的 TIFF／JBIG 链。
- 完整程序身份、源码附件和旧版本身份见 [manifest](docs/releases/manifest.json)；原始验证见 [1.0.1 证据](docs/validation/appimage-1.0.1-2026-10-31.json)。

本次整理时 `releases/1.0.1/` 中仍有清单、许可和源码附件，但 AppImage 本体已不在该目录；以上身份来自冻结发行记录，未重新生成或改写。用户确认以已分发正式版为基线；仓库记录未提供远端公开 Release 地址。

## 已有验证

正式快照记录：前端／工具 16 组、Rust 默认 720 项／全特性 760 项（各 13 忽略）、格式及严格 Clippy 通过。168 个 ELF 来源与 ABI 审计通过；Ubuntu 22.04 Xvfb 免 FUSE、KDE Wayland/FUSE、X11/免 FUSE 启动、WebKit 子进程与隔离数据库检查通过。

本次整理逐项核对源码、测试和构建配置与 `.tools/snapshots/2026-10-31-appimage-1.0.1-formal` 一致，复用上述证据；文档整理不增加平台或真实账号验收结论。

## 已知限制

- GNOME、其他发行版和打包后的完整高 DPI、输入法、下载／系统打开、恢复窗口交互尚未穷尽。
- 新 1／2 星真实写回、完整账号切换与认证失效、长程资源占用仍缺对应实测；超时／未知结果保护保留。
- 当前账号仅内存会话；Konachan、macOS、安全存储与壁纸设置未开放。

待验范围统一见 [TODO](TODO.md)。原仓库试用入口 `bash scripts/run-trial.sh` 仍使用 `.tools/trial-data`，不是正式 AppImage 的数据入口；旧程序、备份和回退脚本保留，具体身份查 manifest。升级与回退见[恢复指南](docs/UPGRADE_RECOVERY.md)。
