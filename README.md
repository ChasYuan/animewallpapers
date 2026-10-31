# animewallpapers

在 Linux 桌面浏览、收藏和下载 yande.re 动漫图片。

animewallpapers 将在线搜索、高清查看、本地图库与下载管理放在一个轻量桌面界面中。当前正式版本为 **1.0.2**，以 **Linux x86_64 AppImage** 分发。

## 功能

- **在线浏览**：标签搜索与补全、分级和组合条件筛选、日／周／月／年上传时段排行、滚动加载与随机浏览。
- **图片查看**：预览与按需高清加载、缩放、标签和来源信息、返回列表时保留浏览位置。
- **我的图库**：本地收藏、浏览与搜索历史、保存查询与默认主页、收藏导入导出。
- **下载管理**：选择保存目录和图片版本、查看进度、取消与重试、重启后核验；同名文件不会被覆盖。
- **源站账号**：可选登录、读取收藏、查看与修改个人评分；3 星对应源站收藏，本地收藏独立管理。
- **桌面体验**：浅蓝界面、系统／浅色／深色主题、网格密度调整、键盘浏览，以及本地快照与恢复副本。

## 获取与启动

使用正式交付中的 `animewallpapers-1.0.2-x86_64.AppImage`。交付同时包含校验清单、许可与对应第三方源码材料；仓库仅跟踪源码和发行记录，二进制附件不纳入 Git。目前仓库没有已核实的 GitHub Release 下载地址。

```bash
chmod +x animewallpapers-1.0.2-x86_64.AppImage
./animewallpapers-1.0.2-x86_64.AppImage
```

若系统无法使用 FUSE：

```bash
./animewallpapers-1.0.2-x86_64.AppImage --appimage-extract-and-run
```

在完整交付目录执行 `sha256sum -c SHA256SUMS` 可核对文件。详细说明见 [1.0.2 发行说明](docs/releases/appimage-1.0.2.md)。

## 系统要求

- Linux x86_64 桌面；glibc ≥ 2.35、GLIBCXX ≥ 3.4.30，并具备所需标准桌面库和图形驱动。
- 已验证 Ubuntu 22.04 基线环境启动，以及 CachyOS／KDE 的 Wayland/FUSE、X11/免 FUSE 启动。
- GNOME、其他发行版及 AppImage 内完整高 DPI、输入法、下载／系统打开与恢复窗口交互仍需扩展验证。

当前维护 yande.re；Konachan、macOS 与自动设置壁纸尚未开放。图片查看和下载有格式、尺寸与内存预算限制，详见 [使用指南](docs/TRIAL.md)。

## 数据与隐私

收藏、历史、设置、下载记录和账号镜像保存在本机。可使用系统钱包记住登录，重启会重新认证并核对账号身份；钱包不可用时只保留内存会话。登录和评分操作会与源站通信。超时或结果未知时先核验，不自动重复写入。

默认数据目录为 `~/.local/share/io.github.ChasYuan.animewallpaper`，缓存目录为 `~/.cache/io.github.ChasYuan.animewallpaper`，遵循 XDG 设置；下载使用你选择的目录。清理缓存不会删除本地收藏或已下载文件。

升级或回退前请退出应用并备份完整数据目录。仓库试用数据不会自动导入正式 AppImage。参见 [隐私说明](docs/PRIVACY.md)与[升级恢复指南](docs/UPGRADE_RECOVERY.md)。

## 1.0.2 更新

增加系统安全存储记住登录、会话内返回／前进和投稿者投稿页；详情默认高清、下载区展开、标签块显示类别并自动换行，已校验高清正文在内存中有界复用。底部数字页码随滚动更新，支持输入页码直接跳转；未设置下载目录时先确认目录。正式交付为本机个人使用包，源码和发行记录同步至私有仓库，没有创建公开 Release。

正式包位于 `releases/1.0.2/`。仓库普通试用仍使用 `.tools/trial-data`，不会自动导入正式数据。验证与边界见 [状态](STATUS.md) 和 [发行说明](docs/releases/appimage-1.0.2.md)。

## 文档与开发

| 内容 | 入口 |
| --- | --- |
| 日常操作 | [使用指南](docs/TRIAL.md) |
| 当前版本与验证边界 | [状态](STATUS.md)、[变更记录](CHANGELOG.md) |
| 待验证事项与后续需求 | [TODO](TODO.md) |
| 源码运行、检查与打包 | [开发指南](docs/DEVELOPMENT.md)、[环境基准](docs/DEVELOPMENT_BASELINE.md) |
| 架构与源站契约 | [架构](docs/ARCHITECTURE.md)、[源站审视](SOURCE_ADAPTER_REVIEW.md) |

技术栈为 Tauri 2、Rust、Svelte 5、TypeScript 与 SQLite。HTTP 和数据库操作统一由 Rust 管理。

## 许可

应用自有代码目前**保留版权，未授予公开复制、修改或再分发许可**，详见[应用许可](docs/APPLICATION_LICENSE.md)。第三方组件与图标适用各自许可证，参见[第三方声明](docs/THIRD_PARTY_NOTICES.md)和[AppImage 许可材料说明](docs/releases/appimage-1.0.2-licenses.md)。图片权利属于各自权利人，请遵守源站条款及作品授权。
