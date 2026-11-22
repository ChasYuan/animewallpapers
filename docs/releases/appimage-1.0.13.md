# animewallpapers 1.0.13 · Linux x86_64 AppImage

本版统一了图库、详情和设置的浅色与深色界面。普通按钮保留凸起轮廓，按下后呈现凹陷。主题、网格密度、站点和画质用同样的凹陷效果标出当前选择。弹窗与搜索补全采用短入场动效，并遵循系统的减少动态效果设置。

「我的标签」集中管理已收藏的单个标签和搜索条件组合，例如同时限定总分和图片尺寸。图库把尺寸、总分和分级收在图片下方的一行。在详情重复选择当前画质会保留缩放。下载、账号和恢复面板直接显示操作结果。

从收藏面板打开图片时，详情可完整显示，关闭后焦点回到收藏条目。使用键盘浏览搜索候选时，当前项会保持在视野内。修复了中文输入法确认选字时误提交搜索，以及在筛选面板按 Alt＋← 时误触浏览后退的问题。

## 启动与升级

将 AppImage 与 `SHA256SUMS` 下载到同一目录。升级前正常退出旧版，备份数据目录及外部下载文件。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.13-x86_64.AppImage
./animewallpapers-1.0.13-x86_64.AppImage
```

无 FUSE 时可追加 `--appimage-extract-and-run`。包内提供 Electron 43.8.6。系统库见附件 `native-requirements.txt`，记住登录需要 Secret Service 和 `/usr/bin/secret-tool`。

1.0.13 沿用 1.0.12 的 SQLite schema 22 与数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。回退时正常退出 1.0.13，再启动保留的 1.0.12 AppImage。恢复备份的步骤见附件 `UPGRADE_RECOVERY.md`，包体及 worker 身份见 `manifest.json`。
