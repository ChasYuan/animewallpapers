# 应用图标来源

2026-10-12用户选定yande.re网站经典favicon。匿名固定HTTPS、禁重定向获取 `https://yande.re/favicon.ico`，200／image/x-icon／1406字节；与Moebooru固定提交 `9b008e51df05449e5fbacc003b5a48c353f2d02e` 的 [public/favicon.ico](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/public/favicon.ico)字节完全一致。

SHA-256：`9a00e259af14e8f824fa0b70cb55f7e2b5e51041b124ca81daf47286fab7e149`。原始16×16 ICO保存在 `yandere-favicon.ico`；PNG以最近邻缩放保留像素外观，桌面大尺寸不会增加原始细节。派生PNG／ICNS用于应用图标。

该固定版本上游 [LICENSE](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/LICENSE)为ISC，完整版权／许可声明保存在 `LICENSE.moebooru`，随本机试用产物保留。本应用为独立客户端，不表示网站官方发行。

复现（使用已安装的ImageMagick与项目Tauri CLI，无需全局安装）：

```bash
magick src-tauri/icons/yandere-favicon.ico -filter point -resize 512x512 -define png:color-type=6 /tmp/animewallpapers-icon.png
node_modules/.bin/tauri icon /tmp/animewallpapers-icon.png --output /tmp/animewallpapers-icons
```

只选取当前桌面目标所需PNG／ICNS；64×64用相同最近邻流程生成，不引入Android／iOS／Windows发行产物。
