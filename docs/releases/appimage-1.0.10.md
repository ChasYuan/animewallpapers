# animewallpapers 1.0.10 Linux x86_64 AppImage

详情评分栏只保留星级、同步和取消评分。同步读取源站最新评分。上次提交结果未定时，先核验是否已生效，源站仍是原评分才补交一次。状态通过同步按钮的加载动效和悬停提示显示。

本版在刷新、高清加载和翻页时保留原控件，以缓慢的背景色变化提示等待。独立状态使用细色带，系统开启减少动态效果时使用静态色。

## 启动

```bash
sha256sum -c SHA256SUMS
./animewallpapers-1.0.10-x86_64.AppImage
```

无 FUSE 时追加 `--appimage-extract-and-run`。应用自带 Electron 43.8.6，目标环境为 Linux x86_64，主要在 CachyOS／KDE 使用。系统库见 `native-requirements.txt`。记住登录依赖 Secret Service 和 `/usr/bin/secret-tool`。

## 升级和回退

正常退出并备份数据目录和外部下载。随包数据位于 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。1.0.10 和 1.0.9 共用 SQLite schema 22。要回退，正常退出后启动原 1.0.9 AppImage，必要时恢复备份。

正式附件由发行 CI 构建并逐项核对摘要后发布。程序身份见 `manifest.json`，运行时对应源码见 `appimage-runtime-sources-1.0.10.tar.gz`。

## 翻图与缩略图

历史慢写入不再阻塞翻图，等待收藏写入时只保留一步翻图目标，过期 A/D／方向键不重放，长按限速。历史写入最多四个在途，失败显示提示。缩略图分级精简为安全／可疑／露骨／未知，悬停保留完整说明。

长时间偶发卡死尚未在同版普通 GUI 复现，不能保证所有卡顿原因已消除；真实钱包、评分补交及普通 AppImage 资源表现仍待实测。
