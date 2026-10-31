# animewallpapers 1.0.1 AppImage

正式文件固定放在仓库二级目录 `releases/1.0.1/`。该目录包含 AppImage、匹配的第三方源码压缩包、许可证、校验文件和版本清单。对外交付时一并提供这些文件；本次没有上传到远端或创建公开 Release。

## 兼容范围

- Linux x86_64 桌面；构建基线为 Ubuntu 22.04，包内 ELF 的最高要求为 GLIBC 2.35、GLIBCXX 3.4.30。Ubuntu 22.04 需安装当前系统更新提供的 libstdc++6。
- 保留系统的 glibc、C++ 运行库、显示驱动、字体及部分标准桌面库，具体名称列在随包 `bundle-audit.json` 的 `system_libraries`。不能只凭 glibc 版本推断任意精简发行版均可运行。
- GTK 3.24.52 使用 X11／Wayland，关闭 Tracker；最终包不包含 TinySPARQL、Tracker typelib、未使用的 TIFF 插件或其 JBIG 依赖。应用现有 JPEG／PNG 解码范围保持不变。
- AppImage 启动运行时从固定源码构建，静态使用 musl，不要求宿主安装 libfuse2。FUSE 不可用时使用免 FUSE 入口。

实际运行检查及未覆盖项记录在随包 `manifest.json` 与仓库验证记录中；不将基线编译等同于所有桌面和发行版实机验收。

## 启动

```bash
chmod +x animewallpapers-1.0.1-x86_64.AppImage
./animewallpapers-1.0.1-x86_64.AppImage
```

免 FUSE 启动：

```bash
./animewallpapers-1.0.1-x86_64.AppImage --appimage-extract-and-run
```

`--build-info` 输出程序版本与特性身份。交付的是普通 Release，未启用 smoke 或受控写回特性。校验文件可用 `sha256sum -c SHA256SUMS` 核对。

## 数据与回退

默认数据目录为 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper`，缓存位于 `${XDG_CACHE_HOME:-~/.cache}/io.github.ChasYuan.animewallpaper`。仓库旧启动入口的 `.tools/trial-data` 保留，不会自动导入、切换或覆盖。下载文件仍使用应用设置中的保存目录。

升级或回退前退出主窗口及恢复副本窗口，备份完整数据目录，包括 SQLite 的 WAL／SHM／journal 旁文件。旧程序和旧备份保留；若未来版本变更数据库结构，使用对应旧备份恢复，不强行让旧程序打开新结构。本次没有修改数据库结构。

## 许可证与对应源码

`licenses/` 保留版权原文，`third-party-sources-1.0.1.tar.zst` 保存精确发行版源包、补丁、GTK、运行时和 MPL Rust 对应源码；`SOURCE-MANIFEST.json` 绑定每份文件。TinySPARQL 的历史许可冲突没有被重新解释，本版本通过去除其依赖链解决分发阻碍。未使用的 TIFF/JBIG 链也从包中裁剪。

动态库可替换：先执行 `--appimage-extract`，替换 `squashfs-root/usr/lib/` 内兼容 ABI 的库，再运行 `squashfs-root/AppRun`。运行时和 GTK 重建方法在源码附件的 `build-recipes/` 中；没有签名强制或库替换限制。第三方权利不受应用自有代码保留版权决定的限制。

构建工具、镜像和缓存位于 `.tools/appimage-build/`，全部为项目专用；宿主 GTK、glibc、FUSE 和全局工具链未被安装或替换。旧 1.0.0 本机 AppImage 保留在 `.tools/releases/`，不改写为本版本。
