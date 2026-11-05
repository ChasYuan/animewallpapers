# animewallpapers

在 Linux 桌面浏览、收藏和下载 yande.re／Konachan 动漫图片。当前本机版本为 **1.0.5 Linux x86_64 AppImage**，统一 Electron43.8.6、原 Svelte 界面与 Rust 业务核心。

已提交并发布 [v1.0.4 私有 Release](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.4)，本地交付与发布附件一致。附件身份与实际检查见[发行记录](docs/validation/appimage-1.0.4-2026-11-05.json)。

1.0.5本机AppImage已打包并核验，私有Release正在通过CI准备；发行进展与身份见[记录](docs/validation/appimage-1.0.5-2026-11-05.json)，变化与操作见[发行说明](docs/releases/appimage-1.0.5.md)。

## 功能

- **在线浏览**：标签搜索与补全、分级和组合条件筛选、日／周／月／年上传时段排行、滚动加载与随机浏览。
- **图片查看**：预览与按需高清加载、缩放、标签和来源信息、返回列表时保留浏览位置。
- **我的图库**：本地收藏、浏览与搜索历史、保存查询与默认主页、收藏导入导出。
- **下载管理**：选择保存目录和图片版本、查看进度、取消与重试、重启后核验；同名文件不会被覆盖。
- **源站账号**：可选登录、读取收藏、查看与修改个人评分；3 星对应源站收藏，本地收藏独立管理。
- **桌面体验**：浅蓝界面、系统／浅色／深色主题、网格密度调整、键盘浏览，以及本地快照与恢复副本。

## 获取与启动

1.0.5本机入口为 `releases/1.0.5/animewallpapers-1.0.5-x86_64.AppImage`；私有Release发布进展见上方记录，不改变仓库可见性。1.0.4附件保留，，二进制附件不进入 Git。

```bash
cd releases/1.0.5
sha256sum -c SHA256SUMS
chmod +x animewallpapers-1.0.5-x86_64.AppImage
./animewallpapers-1.0.5-x86_64.AppImage
```

无 FUSE 时使用 `./animewallpapers-1.0.5-x86_64.AppImage --appimage-extract-and-run`。启动、数据与恢复说明见[使用指南](docs/TRIAL.md#104-双站普通release2026-11-05)及[发行说明](docs/releases/appimage-1.0.4.md)。按用户要求已清理旧版本程序包，不再依赖旧二进制回退；历史源码与文本证据保留。

## 系统要求与验证边界

Linux x86_64，优先当前 CachyOS／KDE。自带 Electron／Node；系统动态库要求见随包 `native-requirements.txt`，记住登录需要可用 Secret Service 与 `/usr/bin/secret-tool`。保留 Chromium 沙箱，不沿用旧 Tauri AppImage 的 Ubuntu 验证。

双站日常业务统一 API；旧 Tauri 外壳及业务 DOM 解析已退役。新产物已完成离线与随包检查，普通 GUI、实际 renderer 沙箱／进程回收、真实钱包重启和 CPU／PSS 尚无新证据。旧候选真实反馈保留原范围，故障恢复专项按用户决定后移，见[状态](STATUS.md)和[待办](TODO.md)。Windows／macOS、自动设置壁纸不在当前交付范围。

## 数据与隐私

收藏、历史、设置、下载记录和账号镜像只保存在本机。两站可选系统钱包重认证并核对稳定身份，浏览器 Session 仅内存；钱包不可用时不作明文回退。登录、读取和明确确认的评分会与源站通信，结果未知时先只读核验。

1.0.4／1.0.5 随包数据共用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，源码入口仍使用 `.tools/electron-d1/`；旧正式包使用原 XDG 应用目录。新包不自动导入其他命名空间；下载保留在你选择的目录。清理缓存不删除本地收藏或下载文件。

切换版本前正常退出并备份完整业务目录与外部下载，不直接复制覆盖旧正式库。详见[隐私说明](docs/PRIVACY.md)和[升级恢复指南](docs/UPGRADE_RECOVERY.md)。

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

## 许可

应用自有代码目前**保留版权，未授予公开复制、修改或再分发许可**，详见[应用许可](docs/APPLICATION_LICENSE.md)。第三方组件与图标适用各自许可证，参见[第三方声明](docs/THIRD_PARTY_NOTICES.md)。当前 Electron 及依赖许可随 AppImage 提供，AppImage 运行时源码另作附件；具体位置见[1.0.4 发行说明](docs/releases/appimage-1.0.4.md)。图片权利属于各自权利人，请遵守源站条款及作品授权。
