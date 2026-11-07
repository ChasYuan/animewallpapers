# animewallpapers 1.0.7 Linux x86_64 AppImage

1.0.7优化界面对齐、收藏搜索与下载面板，继续使用Electron43.8.6、原Svelte及Rust业务核心。无新增依赖或数据库迁移。

## 主要变化

- 导航胶囊与图标按钮等高，日期固定宽度避免点击时移位，下拉箭头内收、跳页数字居中；筛选和设置内部对齐，适配深浅主题及窄窗口。
- 刷新移至前进／后退旁，保留强制刷新、随机换批及加载保护。
- 直接使用原「收藏标签」保存完整搜索，包括 `score:>30` 与组合条件；单标签跨站复用，组合搜索保留原站点，打开沿用当前内容分级。管理、排序、主页与旧收藏保留。
- 搜索条件统一回显在搜索框，支持直接编辑、删除及标签补全；图片区域不再额外显示结果／条件栏，条件搜索不高亮「热门／最新」。
- 下载使用紧凑列表，集中展示名称、状态、来源、画质、体积和进度。主要操作按状态显示，路径和辅助操作收进详情，目录设置默认折叠；未知状态、失败原因与恢复保护保留。

## 启动

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.7-x86_64.AppImage
./animewallpapers-1.0.7-x86_64.AppImage
# 无FUSE时
./animewallpapers-1.0.7-x86_64.AppImage --appimage-extract-and-run
```

适用Linux x86_64，主要环境为CachyOS／KDE，自带Electron／Node。系统库见附件 `native-requirements.txt`。记住登录需要Secret Service与 `/usr/bin/secret-tool`，不可用时仅内存登录。保留Chromium沙箱，不支持 `--no-sandbox`。

标题栏回退：`ANIMEWALLPAPER_SYSTEM_TITLEBAR=1 ./animewallpapers-1.0.7-x86_64.AppImage`；K只读模式仍为 `ANIMEWALLPAPER_K_API_WRITE=0`。

## 升级与回退

正常退出所有旧版本后，备份完整业务目录及外部下载。随包数据目录继续为 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，源码入口仍使用独立的 `.tools/electron-d1/`，不会自动导入。

本版与1.0.6使用相同SQLite schema22，未新增迁移。由1.0.5或更早升级仍会执行既有迁移；回退旧schema版本前，关闭应用、保留当前数据，再恢复升级前完整备份。不要覆盖运行中的数据库及旁文件，保留原版本附件与钱包凭据。

## 验证与限制

发行流程执行完整离线18组、类型检查、Rust默认／全特性、fmt与严格Clippy、受控worker与普通Release实际worker集成；打包后提取核对布局、payload摘要与worker身份，上传草稿后逐项核对附件大小及SHA256才正式发布。精确产物身份见 `manifest.json`、`SHA256SUMS` 和仓库发行记录。

深浅主题、400／760／1280px布局、搜索／收藏恢复及下载操作保护已有完整Svelte应用的合成界面检查。本版普通Electron／KDE、高DPI、真实钱包重启和真实下载文件操作尚无新增实机验收；合成检查及CI不替代这些结果，不扩大真实源站写回授权。

随包许可材料位于 `payload/materials/`，AppImage runtime对应源码另附 `appimage-runtime-sources-1.0.7.tar.gz`。保留现有私有仓库可见性及历史附件。
