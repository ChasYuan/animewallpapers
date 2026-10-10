# Anime Wallpaper

轻量跨平台壁纸应用，计划采用 Tauri 2 + Rust，面向 Linux KDE／GNOME（Wayland、x86_64、Flatpak）与 Apple Silicon macOS 26+。

当前处于开发前规划阶段，尚无可运行应用。

## 开发资料

- [开发 Todo 与推进安排](TODO.md)
- [参考报告需求对照](REFERENCE_REQUIREMENTS.md)
- [源站接入与账号同步审视](SOURCE_ADAPTER_REVIEW.md)
- [GUI 参考](reference/UIrefer.jpg)
- [旧应用复核报告](reference/Yande_LCH_APPX_复核报告.txt)

首版目标为双站浏览／搜索、下载、本地收藏、手动桌面壁纸，以及可选的 Konachan／yande.re 账号收藏与评分读写。应用配置与历史保存在本地，优先验证图片浏览性能。

按 Todo 的 M0 至 M5 分阶段开展工作。Konachan 接入、源站账号契约和两端性能仍需实际验证；仓库初始化不代表已完成应用开发。
