# animewallpapers 1.0.18 · Linux AppImage & Windows Portable EXE

本版在 1.0.17 Linux 基线上新增 **Windows x86_64 单文件免安装便携版**（`animewallpapers-1.0.18-win32-x64-portable.exe`），完整复用同一套 Svelte 5 前端、Electron 43.8.6 宿主与 Rust/SQLite 业务核心（不重复实现业务功能），并通过 GitHub Actions 双平台（`ubuntu-24.04` + `windows-2022`）自动构建与发布。

## 主要变化

- **跨平台薄适配层（零重复业务逻辑）**：
  - Rust 侧将 OS 差异集中于 `backend/src/platform/`（Win32 文件/目录身份、`MoveFileExW` 无覆盖提交、Windows Credential Manager 凭据读写、`ShellExecuteW` 打开文件/目录、父进程句柄看门狗、Windows 非法下载文件名确定性安全清洗与保留设备名处理）。
  - Electron 宿主侧通过 `desktop/platform.cjs` 统一处理跨平台路径、安全实路径校验（兼容 Windows 8.3 短路径并拒绝符号链接/挂载点）、无边框自绘标题栏以及 Windows DPAPI（`v10`）/App-Bound（`v20`）Konachan 会话加密门控。
- **Windows x86_64 单文件免安装便携 EXE**：
  - 原生 Rust Win32 GUI 引导壳（无控制台黑框、内嵌 256×256 应用图标与 `PerMonitorV2` / `asInvoker` 清单），内嵌启用 `EnableCookieEncryption` 的锁定 Electron 43.8.6 运行时与同版 `desktop-worker.exe`。
  - 首次运行自动流式校验 SHA-256 并原子释放至 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.portable-runtime\`（与业务数据目录物理隔离），二次启动直接命中校验缓存秒开；升级新版自动回收旧运行时缓存。
  - 用户数据统一保存在 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\`，直接替换新版便携 EXE 即可无感延续原数据与设置。
- **双平台稳定修复与 CI 加固**：
  - 修复 `login_persistence` 目录同步在 Windows 上的权限报错、修复 `cancel` 后立即登录触发 `busy` 竞态、启用 Windows 侧 Konachan 会话能力与收藏导出目录选择，并修复测试清理钩子顺序与 NTFS 目录重命名语义差异。

## Linux x86_64 启动与升级

将 `animewallpapers-1.0.18-x86_64.AppImage` 与 `SHA256SUMS` 下载到同一目录，升级前正常退出旧版：

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.18-x86_64.AppImage
./animewallpapers-1.0.18-x86_64.AppImage
```

无 FUSE 时可追加 `--appimage-extract-and-run`。系统库见附件 `native-requirements.txt`，记住登录与 Konachan 加密持久会话需要 Secret Service（如 `ksecretd`/`gnome-keyring`）和 `/usr/bin/secret-tool`。

## Windows x86_64 单文件便携版启动与升级

将 `animewallpapers-1.0.18-win32-x64-portable.exe` 与 `SHA256SUMS-windows` 下载到同一目录：

```powershell
Get-FileHash .\animewallpapers-1.0.18-win32-x64-portable.exe -Algorithm SHA256
# 对照 SHA256SUMS-windows 核对一致后直接双击运行
```

- **免安装、零注册表写入**：直接双击运行；首次运行约 1–2 秒完成完整性校验与运行时释放，之后每次启动直接秒开。
- **SmartScreen 提示**：本私有版本未购买商业代码签名，首次运行出现 Windows SmartScreen 提示时点击「更多信息 → 仍要运行」即可。
- **常用开关**：命令行设置 `ANIMEWALLPAPER_K_API_WRITE=0` 以只读模式启动；设置 `ANIMEWALLPAPER_SYSTEM_TITLEBAR=1` 回退原生系统标题栏。
- **验证边界提示**：Windows 便携 EXE 已在 GitHub Actions `windows-2022` 完成原生 Rust/Clippy/单测、真实 `desktop-worker.exe` 集成及便携 EXE 首次自解压/二次缓存命中端到端自检；**Windows 真实桌面 GUI 验收（W4：自绘标题栏、Credential Manager 记住登录、Konachan 持久预热与下载打开）留待发布后实机试跑确认**。

## Schema 23 兼容与回退

双平台共用 **SQLite schema 23**（Linux 沿用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，Windows 使用 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\`）。Linux 1.0.15–1.0.18 同属 schema 23，可在正常退出后直接回退；从 1.0.6–1.0.14（schema 22）升级会自动迁移，回退需使用升级前备份。详细步骤见 `UPGRADE_RECOVERY.md`，完整身份见 `manifest.json`（Linux）与 `manifest-windows.json`（Windows）。
