# animewallpapers 1.0.11 Linux x86_64 AppImage

统一浅蓝与深色新拟物界面，补齐下拉菜单、搜索补全、标签、设置、账号和恢复面板的材质与交互反馈。搜索框旁可直接收藏查询，双站切换与随机入口直接可达。

详情采用75:25主辅布局，标签在底部固定区域内滚动，下载版本常显。返回按钮仅保留图标，查看详情时可使用标题栏设置和下载入口。S／↓提交源站三星评分，Shift＋方向键平移图片。

图片缓存写入采用有界后台队列，预览释放保留控制容量，减少慢磁盘与请求积压对翻图和资源释放的影响。历史慢写入、过期输入和长按保护继续生效。

## 2026-11-11 同版本重新发布

补入“我的图库”按钮样式修正、等宽中文分级徽标及新拟物层级优化：详情分区与标签减少阴影叠加，下载行简化为分隔线，设置选中态更清晰，下拉选项平整化，搜索图标和详情文字更易辨认。数据库与数据目录不变。原2026-11-10附件保留在 `v1.0.11-original-20261110` 历史发布，当前附件以新的 `manifest.json` 和 `SHA256SUMS` 为准，不能仅凭版本号区分。

## 启动

下载附件后执行：

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.11-x86_64.AppImage
./animewallpapers-1.0.11-x86_64.AppImage
```

无 FUSE 时追加 `--appimage-extract-and-run`。内置 Electron 43.8.6，目标为 CachyOS／KDE／Linux x86_64。系统库见 `native-requirements.txt`，记住登录需要 Secret Service 和 `/usr/bin/secret-tool`。

## 数据与回退

正常退出并备份数据目录与外部下载后升级。随包数据目录为 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。数据库仍为 SQLite schema 22，与1.0.10一致。回退时正常退出新版，再运行保留的1.0.10 AppImage，必要时恢复备份。源码试用数据位于仓库 `.tools/electron-d1/`，与随包数据独立。

程序与构建身份见 `manifest.json`，运行时源码见 `appimage-runtime-sources-1.0.11.tar.gz`。发行 CI 完成离线检查、Rust检查、1.0.10合成升级回归、打包及附件摘要核验后发布。

## 验证范围

普通 KDE 窗口、深浅主题与高DPI、真实钱包重启、评分一次补交、媒体边界及短时资源表现仍需实机补验。长时间偶发卡顿尚无同版完整实测结论。系统减少动态效果与高对比度保护保留。
