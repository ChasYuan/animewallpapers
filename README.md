# animewallpapers

**在 Linux 桌面，发现、收藏并保存喜欢的动漫图片。**

将 Yande.re 与 Konachan 放进同一个桌面应用，从标签搜索到高清查看，再到收藏与下载，让喜欢的作品留在手边。

[下载 1.0.10](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.10) · [使用指南](docs/TRIAL.md) · [更新记录](CHANGELOG.md)

## 功能

- **发现作品** — 双站切换、标签补全、热门与随机浏览，支持尺寸、评分和内容分级筛选。
- **专注看图** — 紧凑网格、高清缩放、连续切图与键盘操作。
- **整理收藏** — 本地收藏、常用标签、浏览历史与收藏清单导入／导出。
- **保存图片** — 按需选择画质，管理下载进度、取消与重试，同名文件不覆盖。
- **按需登录** — 查看源站收藏、修改个人评分；两站账号独立，记住的凭据由系统钱包保存。

支持系统／浅色／深色主题、可调网格密度与局部磨砂效果。本地收藏独立于源站账号，不会自动上传。

## 开始使用

当前提供 **Linux x86_64 AppImage**，主要使用环境为 **CachyOS／KDE**，自带桌面运行时。

从 [v1.0.10 发布页](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.10) 下载 AppImage 与校验文件，放在同一目录后运行。仓库与 Release 当前为私有，需要相应访问权限。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.10-x86_64.AppImage
./animewallpapers-1.0.10-x86_64.AppImage
```

无 FUSE 时，启动命令末尾加 `--appimage-extract-and-run`。记住登录需要可用的 Secret Service 与 `/usr/bin/secret-tool`，不可用时仅在内存中登录。

首次打开后选择站点，按需调整内容分级，再输入标签搜索。**分级默认 All，源站包含成人内容。** 当前不提供 Windows／macOS 版本或自动设置桌面壁纸功能。

**升级前请正常退出并备份数据。** 1.0.10 与 1.0.6 至 1.0.8 共用数据库版本 22。升级和回退步骤见[升级与恢复](docs/UPGRADE_RECOVERY.md)，本版验证范围见[当前状态](STATUS.md)。

## 开发与文档

基于 **Electron · Svelte 5 · TypeScript · Rust · SQLite**。界面、桌面会话与业务核心分工独立，两站日常业务通过 API 完成。

- [开发指南](docs/DEVELOPMENT.md) — 环境准备、源码运行、检查与打包
- [架构说明](docs/ARCHITECTURE.md) — 模块职责与调用链
- [发行说明](docs/releases/appimage-1.0.10.md) — 本版变化、依赖与限制
- [隐私说明](docs/PRIVACY.md) — 本地数据与凭据处理

## 许可

自有代码保留版权，暂未授予公开复制、修改或再分发许可，见[应用许可](docs/APPLICATION_LICENSE.md)与[第三方声明](docs/THIRD_PARTY_NOTICES.md)。图片权利属于各自权利人，请遵守源站条款及作品授权。
