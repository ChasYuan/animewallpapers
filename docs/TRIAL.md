# 使用指南

更新：2026-12-27。当前正式版为 **1.0.18**（Linux x86_64 AppImage 与 Windows x86_64 单文件便携 EXE）。版本身份与验证边界见[当前状态](../STATUS.md)，更新内容见[发行说明](releases/appimage-1.0.18.md)。

## 1.0.18 正式下载与启动

### Linux x86_64（AppImage）

从 [v1.0.18 发布页](https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.18) 下载 AppImage 与 `SHA256SUMS`，在同一目录校验并启动：

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.18-x86_64.AppImage
./animewallpapers-1.0.18-x86_64.AppImage
```

- **无 FUSE 环境**：在启动命令末尾加 `--appimage-extract-and-run`。
- **只读模式（禁用 Konachan 评分提交）**：`ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers-1.0.18-x86_64.AppImage`。
- **回退系统标题栏**：临时设置 `ANIMEWALLPAPER_SYSTEM_TITLEBAR=1`（仅影响本次启动，不改设置或数据）。
- **数据目录与回退**：随包版使用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，数据库沿用 SQLite **schema 23**（与 1.0.15–1.0.17 完全兼容，可直接正常退出回退；自 1.0.6–1.0.14 schema 22 自动平滑升级，如需回退至 1.0.14 及更早版本请使用升级前快照或完整目录备份）。备份与跨版本细节见[升级与恢复](UPGRADE_RECOVERY.md)。

### Windows x86_64（单文件免安装便携 EXE）

从 [v1.0.18 发布页](https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.18) 下载 `animewallpapers-1.0.18-win32-x64-portable.exe` 与 `SHA256SUMS-windows`：

```powershell
Get-FileHash .\animewallpapers-1.0.18-win32-x64-portable.exe -Algorithm SHA256
```

- 校验一致后直接双击运行（免安装、不写注册表；首次运行约 1–2 秒释放并校验运行时，二次启动秒开）。
- 首次遇未签名 Windows SmartScreen 提示时，点击「更多信息 → 仍要运行」即可。
- **数据与缓存目录**：业务数据位于 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\`（与便携运行时缓存 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.portable-runtime\` 物理隔离）；升级新版便携 EXE 直接运行即可延续数据并自动清理旧运行时缓存。
- **只读模式／系统标题栏**：命令行分别设置 `ANIMEWALLPAPER_K_API_WRITE=0` 或 `ANIMEWALLPAPER_SYSTEM_TITLEBAR=1` 后启动。

## 本机源码启动（开发与试用）

源码启动器依赖本机已有 `/usr/lib/electron43/electron`，使用独立试用目录 `.tools/electron-d1/{data,profile}`，与正式 AppImage 数据隔离且不自动导入。关闭其他窗口后在仓库根目录运行：

```bash
bash scripts/run-electron-trial.sh
```

常用参数与排查：

- `--debug`：启动 debug 构建；`--konachan-read-only`：关闭 Konachan 评分提交；`--encrypted-runtime`：改用项目内锁定加密 Electron 副本。
- 若启动提示 `desktop_build_changed`，先用项目锁定工具链重建再启动：

```bash
PATH="$PWD/.tools/pinned-node-bin:$PATH" npm run build:desktop
```

## 日常操作速查

- **浏览与筛选**：工具栏切换 Yande.re／Konachan、热门（日／周／月／年）／最新／随机与内容分级（默认 All，源站含成人内容）。筛选面板支持宽度、高度、画面比例、总评分与日期条件，并与单行搜索框双向同步；按 `/` 或 `Ctrl+K` 可快速聚焦搜索框。
- **我的标签与我的图库**：「我的标签」保存单个标签或完整搜索条件（最多 20 条，可改名、排序、批量删除、设默认主页）；「我的图库」包含本地收藏（支持 JSON 导入／导出）、查询历史与图片查看历史，收藏与查看历史看图均支持页内连续切换。
- **看图与快捷键**：
  - 详情：`←`/`→` 或 `A`/`D` 连续切图（到页边界自动翻页），`F` 切换本地收藏，`S` 或 `↓` 提交源站 3 星评分，滚轮／双击或 `+`/`-` 缩放（切换清晰度保持当前缩放），放大后拖动或 `Shift+方向键` 平移，`0` 适应窗口，`Esc` 返回。
  - 主列表：方向键／`Home`/`End`/`PageUp`/`PageDown` 移动焦点，`Enter`/空格打开详情，`Alt+←`/`→` 前进后退，`/` 或 `Ctrl+K` 聚焦搜索框。
- **双站账号与验证**：右上角账号入口支持在面板内直接切换两站登录，已登录时带状态指示，勾选「记住登录」将凭据交系统钱包（需 Secret Service 与 `/usr/bin/secret-tool`），不可用时仅本次有效。Konachan 通过真系统密钥环（`v11`）加密门控时启用受控持久 Session 并在重启后静默预热，有效期内免重复弹窗；仅遇访问验证时自动弹出官网窗口，通过后自动核验并刷新；网络或钱包恢复后可在账号面板的「登录遇到问题？」手动恢复已保存登录。
- **下载与备份**：详情右侧直接按版本下载，不覆盖同名文件；右上角下载面板管理目录、进度、取消与核验重试。设置中的「数据库快照」用于创建／核验快照与独立恢复副本。

## 历史版本追溯

历代版本变化见[更新记录](../CHANGELOG.md)，各版随包说明见 `docs/releases/appimage-*.md`，早期源码试用与临时候选步骤已归档于 Git 历史（提交 `2e77f0f` 及以前）。
