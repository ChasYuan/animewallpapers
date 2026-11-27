# animewallpapers 1.0.14 · Linux x86_64 AppImage

本版聚焦日常浏览、看图与账号交互体验提升，并精简文档与历史冗余代码。

详情看图新增 `F` 快捷键切换本地收藏、左键双击以点击位置为中心在 100% 与 200% 间切换缩放，以及切换清晰度（高清／JPEG／原图）时保留当前缩放与平移位置；本地收藏与图片查看历史中打开详情后支持 `←`/`→` 或 `A`/`D` 页内连续切图，关闭时焦点回到最后查看条目。

主界面新增 `/` 与 `Ctrl+K` 快速聚焦并全选搜索框、搜索框一键清空按钮，以及在「筛选」面板补齐画面比例与总评分条件。账号登录弹窗内可直接切换 Yande.re 与 Konachan，顶栏账号按钮增加已登录状态指示点，下载按钮增加进行中任务指示点；下载面板空闲时暂停后台每秒轮询，缩略图解码后平滑淡入并遵循系统减少动态效果设置。

同步移除未接入生产入口的退役组件、旧版源站收藏镜像前端代码与零引用文案／样式，精简项目文档并将历代一次性发布工作流合并为单份参数化工作流。

## 启动与升级

将 AppImage 与 `SHA256SUMS` 下载到同一目录。升级前正常退出旧版，备份数据目录及外部下载文件。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.14-x86_64.AppImage
./animewallpapers-1.0.14-x86_64.AppImage
```

无 FUSE 时可追加 `--appimage-extract-and-run`。包内提供 Electron 43.8.6。系统库见附件 `native-requirements.txt`，记住登录需要 Secret Service 和 `/usr/bin/secret-tool`。

1.0.14 沿用 1.0.13 的 SQLite schema 22 与数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。回退时正常退出 1.0.14，再启动保留的 1.0.13 AppImage。恢复备份的步骤见附件 `UPGRADE_RECOVERY.md`，包体及 worker 身份见 `manifest.json`。
