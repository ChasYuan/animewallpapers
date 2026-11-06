# animewallpapers 1.0.6 Linux x86_64 AppImage

1.0.6升级Material风格界面，整合标题栏搜索与常用操作，新增可记忆的磨砂开关、热门／最新列表复用、收藏标签独立页和连续看图。使用Electron43.8.6、原Svelte与Rust业务核心，普通Release。

## 启动

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.6-x86_64.AppImage
./animewallpapers-1.0.6-x86_64.AppImage
# 无FUSE时
./animewallpapers-1.0.6-x86_64.AppImage --appimage-extract-and-run
```

适用Linux x86_64，当前主要环境为CachyOS／KDE。自带Electron／Node；系统库见`native-requirements.txt`。记住登录需要可用Secret Service与`/usr/bin/secret-tool`；不可用时仅内存登录。保留Chromium沙箱，不支持`--no-sandbox`。

## 主要变化

- Material圆角控件、统一图标、浅色／深色语义配色与局部磨砂浮层；设置中的透明开关立即生效，正常重启保持选择，图片区域保持清晰。
- 搜索、前进后退、帮助、设置、账号和下载整合到48px标题栏；保留原生窗口按钮，窄窗口自动两行。站点下拉菜单跟随主题，任务栏使用应用品牌图标。
- 公开热门／最新复用5分钟内的成功列表、分页与位置，最多4份；沿用已有图片缓存。手动刷新强制更新，账号变化、验证恢复与清缓存使相关列表失效；随机、附加筛选、失败及空结果不进入该列表缓存。
- 收藏标签独立成页，与热门／最新并列；保留编辑、排序、批量删除、默认主页及旧书签，浏览图片时释放顶部空间。
- 详情首／页末自动预加载相邻页、复用在途请求并同步主分页；修复首次默认高清和补页重置画质。左右／A／D切图，S评3星，Ctrl＋S保存，关闭后定位当前图片。
- Konachan验证提示收为紧凑错误与一个手动打开按钮，手动打开后可展开恢复入口；保留自动弹窗与验证后刷新。

标题栏兼容回退：`ANIMEWALLPAPER_SYSTEM_TITLEBAR=1 ./animewallpapers-1.0.6-x86_64.AppImage`。K只读模式继续使用`ANIMEWALLPAPER_K_API_WRITE=0`，两站认证与评分的既有保护不变。

## 升级与回退

1.0.4／1.0.5／1.0.6共用`${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`；源码入口仍为仓库`.tools/electron-d1/`，不会自动导入。

**首次启动1.0.6前正常关闭所有版本，备份完整业务目录及外部下载。** 本版SQLite从21升级到22以保存透明开关；旧设置默认开启。不要将升级后的数据库直接交给1.0.5。回退时先关闭新版、保留当前数据，再恢复升级前完整备份并使用保留的1.0.5附件；升级后新增记录不会自动回写到旧备份。不覆盖运行中的SQLite及旁文件，不删除钱包凭据。

## 验证与限制

本地完整离线18组、类型检查、Rust默认／全特性、fmt与严格Clippy已通过；本地6项回环端口测试因环境限制过滤，由发行CI完整运行。精确源码、打包提取、文件摘要、布局与实际worker身份见`manifest.json`、`SHA256SUMS`及仓库发行记录。

本版普通GUI、KDE原生标题栏／站点菜单／任务栏实际效果、真实钱包重启、缓存实际请求量与CPU／PSS尚无新增实测；离线与CI不替代实机验收。故障专项继续保留原范围。

许可材料位于随包`payload/materials/`，AppImage runtime对应源码另附`appimage-runtime-sources-1.0.6.tar.gz`。不捆绑宿主共享库，不改变应用／图标授权范围或现有私有仓库可见性。
