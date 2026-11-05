# animewallpapers

当前交付动作：按用户2026-11-05明确要求，1.0.4已增加AppImage封装并通过本地提取／摘要／实际worker检查，正在提交及发布到现有私有GitHub仓库。正式入口为`releases/1.0.4/animewallpapers-1.0.4-x86_64.AppImage`；最终附件身份以发布页和随包manifest为准。过往本地release／程序副本与构建缓存将清理，用户数据和历史文本证据保留。当前状态见[发行记录](docs/validation/appimage-1.0.4-2026-11-05.json)。


在 Linux 桌面浏览、收藏和下载 yande.re／Konachan 动漫图片。

animewallpapers 将在线搜索、高清查看、本地图库与下载管理放在同一个桌面界面中。当前本机交付为 **1.0.4 Linux x86_64 双站普通Release目录**，自带Electron43.8.6；旧正式 **1.0.3 AppImage**及冻结候选保留回退。

当前启动见[1.0.4使用指南](docs/TRIAL.md#104-双站普通release2026-11-05)。双站日常业务统一API；旧Tauri外壳／业务DOM解析及专属依赖已退役。正常读取、钱包恢复和指定单图写回已有各自旧候选反馈；本轮新包通过离线及随包校验，新GUI与资源采样未验。故障恢复专项按用户决定后移，实际范围见[状态](STATUS.md)。

## 功能

- **在线浏览**：标签搜索与补全、分级和组合条件筛选、日／周／月／年上传时段排行、滚动加载与随机浏览。
- **图片查看**：预览与按需高清加载、缩放、标签和来源信息、返回列表时保留浏览位置。
- **我的图库**：本地收藏、浏览与搜索历史、保存查询与默认主页、收藏导入导出。
- **下载管理**：选择保存目录和图片版本、查看进度、取消与重试、重启后核验；同名文件不会被覆盖。
- **源站账号**：可选登录、读取收藏、查看与修改个人评分；3 星对应源站收藏，本地收藏独立管理。
- **桌面体验**：浅蓝界面、系统／浅色／深色主题、网格密度调整、键盘浏览，以及本地快照与恢复副本。

## 获取与启动

当前普通Release位于`.tools/desktop-packages/animewallpapers-1.0.4-linux-x86_64/`；在该目录核对`sha256sum -c SHA256SUMS`后执行`./animewallpapers`。详细数据与回退说明见[使用指南](docs/TRIAL.md#104-双站普通release2026-11-05)。以下为旧1.0.3 AppImage入口。


使用正式交付中的 `animewallpapers-1.0.3-x86_64.AppImage`。交付同时包含校验清单、许可与对应第三方源码材料；仓库仅跟踪源码和发行记录，二进制附件不纳入 Git。目前仓库没有已核实的 GitHub Release 下载地址。

```bash
chmod +x animewallpapers-1.0.3-x86_64.AppImage
./animewallpapers-1.0.3-x86_64.AppImage
```

若系统无法使用 FUSE：

```bash
./animewallpapers-1.0.3-x86_64.AppImage --appimage-extract-and-run
```

在完整交付目录执行 `sha256sum -c SHA256SUMS` 可核对文件。详细说明见 [1.0.3 发行说明](docs/releases/appimage-1.0.3.md)。

## 系统要求

1.0.4当前面向CachyOS／KDE／Linux x86_64，系统动态依赖以包内`native-requirements.txt`为准；钱包另需可用Secret Service及`secret-tool`。不依赖全局Electron／Node，不沿用旧包的平台验证。以下Ubuntu／AppImage基线仅对应1.0.3。


- Linux x86_64 桌面；glibc ≥ 2.35、GLIBCXX ≥ 3.4.30，并具备所需标准桌面库和图形驱动。
- 已验证 Ubuntu 22.04 基线环境启动，以及 CachyOS／KDE 的 Wayland/FUSE、X11/免 FUSE 启动。
- GNOME、其他发行版及 AppImage 内完整高 DPI、输入法、下载／系统打开与恢复窗口交互仍需扩展验证。

正式1.0.3只开放 yande.re，Konachan开发候选见下文；Windows／macOS和自动设置壁纸不在当前交付范围。图片查看和下载有格式、尺寸与内存预算限制，详见 [使用指南](docs/TRIAL.md)。

1.0.4已完成API与桌面框架统一；当前限制集中在新产物实机反馈，故障恢复专项后移。执行与接受边界只在[TODO](TODO.md)维护。

## 数据与隐私

正式1.0.3的收藏、历史、设置、下载记录和账号镜像保存在本机。该版本可使用系统钱包记住登录，重启会重新认证并核对账号身份；钱包不可用时只保留内存会话。登录和评分操作会与源站通信。超时或结果未知时先核验，不自动重复写入。

默认数据目录为 `~/.local/share/io.github.ChasYuan.animewallpaper`，缓存目录为 `~/.cache/io.github.ChasYuan.animewallpaper`，遵循 XDG 设置；下载使用你选择的目录。清理缓存不会删除本地收藏或已下载文件。

升级或回退前请退出应用并备份完整数据目录。仓库试用数据不会自动导入正式 AppImage。参见 [隐私说明](docs/PRIVACY.md)与[升级恢复指南](docs/UPGRADE_RECOVERY.md)。

## 1.0.3 更新

简化登录与筛选入口，采用紧凑磁贴界面，增加图库内编辑的“灵感书签”；修正缩放时预览组件复用、取消与高清等待边界。预览和高清共用默认 5 GiB 可调整磁盘缓存，账号与平台边界已为后续扩展准备。Konachan 仍未开放。

正式包位于 `releases/1.0.3/`，源码与发行记录同步私有仓库，不创建公开 Release。升级包含迁移 020，回退 1.0.2 必须恢复升级前完整数据备份，详见[升级恢复指南](docs/UPGRADE_RECOVERY.md)。仓库普通试用入口保留旧身份，不自动替换或导入正式数据。

## 文档与开发

| 内容 | 入口 |
| --- | --- |
| 日常操作 | [使用指南](docs/TRIAL.md) |
| 当前版本与验证边界 | [状态](STATUS.md)、[变更记录](CHANGELOG.md) |
| 待验证事项与后续需求 | [TODO](TODO.md) |
| 双站统一与当前环境交付方向 | [版本路标](ROADMAP.md) |
| 源码运行、检查与打包 | [开发指南](docs/DEVELOPMENT.md)、[环境基准](docs/DEVELOPMENT_BASELINE.md) |
| 架构与源站契约 | [架构](docs/ARCHITECTURE.md)、[源站审视](SOURCE_ADAPTER_REVIEW.md) |

开发入口使用Electron、Rust、Svelte5、TypeScript与SQLite：`desktop/`负责桌面外壳与受限会话传输，`backend/`负责Rust业务核心（原`src-tauri/`）。Y业务使用API；K使用固定同Session API，现行边界见[架构](docs/ARCHITECTURE.md#当前迁移实现与兼容退出条件)。源码运行与检查以[开发指南](docs/DEVELOPMENT.md)为准。

1.0.3 本机候选入口保留为历史试用记录；正式版本使用上面的 AppImage。实际验证及待验边界见[状态](STATUS.md)。

## 许可

应用自有代码目前**保留版权，未授予公开复制、修改或再分发许可**，详见[应用许可](docs/APPLICATION_LICENSE.md)。第三方组件与图标适用各自许可证，参见[第三方声明](docs/THIRD_PARTY_NOTICES.md)和[AppImage 许可材料说明](docs/releases/appimage-1.0.3-licenses.md)。图片权利属于各自权利人，请遵守源站条款及作品授权。
