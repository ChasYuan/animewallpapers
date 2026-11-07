# 当前 AppImage 工具

当前交付复用 `scripts/build_desktop.py`、`scripts/package_desktop.py` 和 `scripts/package_appimage.py`，不再包含 Tauri／GTK 容器构建、冻结 AppDir 修补或旧 ABI 审计链。

1. `npm run build:desktop` 构建同版 Svelte 和普通 Rust worker，写入并核对构建清单。
2. `python3 scripts/prepare_appimage_tools.py --download` 在项目内取得锁定官方工具与对应源码；已有缓存时省略下载参数只核对。
3. `python3 scripts/package_appimage.py` 按统一版本封装到全新 `releases/<版本>/`，拒绝覆盖；提取检查全部 payload、布局、运行时代码段和实际 worker 身份。

`electron-runtime.json` 锁定官方 Electron43.8.6 档案，`electron_runtime.py` 核对完整文件集、摘要与模式并设置加密 Cookie fuse。`electron-launch` 仅禁用不可随 AppImage 提供的 setuid helper，保留 Chromium 用户命名空间和 renderer 沙箱，不使用 `--no-sandbox`。

`toolchain-1.0.7.json` 锁定固定版本appimagetool 1.9.1（不使用可变continuous工具地址）、type2-runtime 与对应源码摘要；不复制宿主共享库进包。许可材料由 `package_materials.py` 有界读取，当前无 MPL／本地补丁依赖；新增此类依赖须提供匹配源码，不复用旧 Tauri 材料。

当前发布身份和实机限制见 [STATUS](../../STATUS.md)，命令及检查见[开发指南](../../docs/DEVELOPMENT.md)。1.0.6已发布，1.0.5及1.0.4附件仍保留；已发布附件保持冻结；旧构建方法通过 Git 历史追溯。

1.0.7的zlib源码改用上游GitHub固定v1.3.2附件，SHA256保持原值；原官网归档在发行CI中摘要不符时被拒绝。旧版工具锁保留，不放宽下载校验。
