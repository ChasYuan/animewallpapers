# 应用图标来源

1.0.2 按用户 2026-10-31 的明确要求，将 `reference/store-screenshots/store_tile_620.png` 用作 Linux 应用图标，早期试用将 `store_hero_2400x1200.png` 裁去周围空白用于页眉。按后续反馈，当前标题栏、页眉和浏览器页签统一使用不带站点文字的 tile，标题下也不再显示站点名；原始文件保留不变。标题栏显式引用内嵌 PNG 设置，已用本窗口 X11 图标像素与素材逐项比对。

PNG 使用已安装的 ImageMagick 按 32、64、128、256、512 像素等比缩放。`src/assets/brand-tile.png` 保留原图，`src/assets/brand-hero.png` 仅裁剪空白。

这些图片来自用户指定的旧应用商店参考材料，作品版权归原权利人；本仓库没有独立的再分发许可证，不能把旧 favicon 的 ISC 授权套用于这些素材。当前交付限用户要求的个人试用与私有仓库同步，公开发行前仍需解决素材授权。

旧 `yandere-favicon.ico`、`icon.icns` 和 `LICENSE.moebooru` 保留来源历史，1.0.2 Linux 配置选用新 PNG，待后续打包，不声称新的 macOS 验收。旧 favicon 原 SHA-256：`9a00e259af14e8f824fa0b70cb55f7e2b5e51041b124ca81daf47286fab7e149`；对应 Moebooru 固定提交 `9b008e51df05449e5fbacc003b5a48c353f2d02e`，适用随目录 ISC 原文。

## KDE 标题栏的桌面入口覆盖

2026-10-31 用户反馈原生左上角仍为旧头像。程序 `_NET_WM_ICON` 的 tile 像素正确，但 KDE 根据 `StartupWMClass=anime-wallpaper` 匹配到了已安装的 `animewallpapers.desktop`，其 `Icon` 仍为旧图。[KWin 的图标读取实现](https://github.com/KDE/kwin/blob/master/src/x11window.cpp) 会优先读取桌面入口图标，因此不能仅用窗口图标属性断言最终呈现正确。

诊断时曾仅修改该入口 Icon 字段并备份原文件；已打开的窗口仍缓存旧图标。用户随后确认清理旧安装入口，该入口现已不存在。经原入口重新启动同一普通试用版，包含原生装饰的截图已确认 tile 生效，见 [证据](../../docs/validation/linux-kde-titlebar-icon-2026-10-31.json)。清理期间项目 `icon.png` 也被移除，保留该删除；Linux 配置实际选用的 32／128／256 PNG 和运行时显式引用的 `128x128.png` 均保留。后续正式打包还须核对安装桌面文件与图标资源；本次未生成新包。
