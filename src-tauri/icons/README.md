# 应用图标来源

1.0.2 按用户 2026-10-31 的明确要求，将 `reference/store-screenshots/store_tile_620.png` 用作 Linux 应用图标，早期试用将 `store_hero_2400x1200.png` 裁去周围空白用于页眉。按后续反馈，当前标题栏、页眉和浏览器页签统一使用不带站点文字的 tile，标题下也不再显示站点名；原始文件保留不变。标题栏显式引用内嵌 PNG 设置，已用本窗口 X11 图标像素与素材逐项比对。

PNG 使用已安装的 ImageMagick 按 32、64、128、256、512 像素等比缩放。`src/assets/brand-tile.png` 保留原图，`src/assets/brand-hero.png` 仅裁剪空白。

这些图片来自用户指定的旧应用商店参考材料，作品版权归原权利人；本仓库没有独立的再分发许可证，不能把旧 favicon 的 ISC 授权套用于这些素材。当前交付限用户要求的个人试用与私有仓库同步，公开发行前仍需解决素材授权。

旧 `yandere-favicon.ico`、`icon.icns` 和 `LICENSE.moebooru` 保留来源历史，1.0.2 Linux 配置选用新 PNG，待后续打包，不声称新的 macOS 验收。旧 favicon 原 SHA-256：`9a00e259af14e8f824fa0b70cb55f7e2b5e51041b124ca81daf47286fab7e149`；对应 Moebooru 固定提交 `9b008e51df05449e5fbacc003b5a48c353f2d02e`，适用随目录 ISC 原文。
