# AppImage 1.0.1 许可材料范围

最终 AppDir 的 168 个 ELF 与容器安装文件按 `.text` SHA-256 对照；原文件及打包后的摘要、DT_NEEDED、符号版本分别记录。142 个 Ubuntu 二进制／资源包对应 86 个精确版本源包，附包版权文件、通用许可原文、`.dsc`、上游源码及发行版补丁。GTK 另使用官方 3.24.52 档案。这里只对应这一版 Linux x86_64 交付，不沿用旧 CachyOS 包的许可结论。

- TinySPARQL 的旧声明冲突保留历史证据。本版本的 GTK 配置为 `tracker3=false`，不含该库、Tracker 适配器或相关 typelib；静态依赖审计和三个启动进程映射均未发现它。
- 打包插件曾额外带入 TIFF → JBIG；JBIG 包原文明确为 GPL-2+。本应用解码范围是 JPEG／PNG，已去掉未使用的 TIFF loader、专属库及其缓存条目。裁剪前核对其他 ELF 不引用这些库，最终审计禁止再次带入。
- 包级版权文件常同时包含库、命令行工具和构建脚本，不能只看第一段。colord 的 `lib/colord/*` 为 LGPL-2.1+；keyutils 的 `keyutils.*` 为 LGPL；util-linux 的 libblkid／libmount 按其库声明处理。没有把包内工具的 GPL 概述当成库许可，也没有删掉原文中不同范围的声明。
- libidn2 2.3.2 源码 `lib/idn2.h`、`lib/lookup.c` 明确提供 LGPL-3+／GPL-2+ 选择，本交付采用 LGPL 路径；保留完整源包和原文。DBus 的明确双重选择采用 AFL-2.1，libcap 采用 BSD 路径，zstd 库采用 BSD 路径；GCC 运行库保留相应运行库例外。AND 条件和各文件附加声明继续保留。
- Rust／前端原文合集随包提供；五个 MPL Rust 原档案、glib 补丁树和来源记录另附。前端模块图与产物字节核对通过，实际运行依赖为 Svelte 和 Tauri API；is-reference／locate-character 仅为构建范围，未进入最终前端。
- AppImage runtime 从 `fedfad51acc2860b2916a1eef32ba4a500ff31ef` 构建，libfuse／squashfuse 原档案通过上游固定哈希；musl／zlib／zstd／mimalloc 原档案通过匹配 Alpine 配方的 SHA-512。完整源档案、补丁、配方及许可原文随附件提供，含静态 LGPL 库的重建条件。

LGPL 动态库可在解包后替换；运行时提供完整源码以便重建和重新链接。包没有签名强制或阻止库替换的机制。应用自有代码保留版权，不限制第三方组件按其许可证享有的权利。对外提供 AppImage 时，同版本的源码附件、许可材料和校验文件应一并提供，不能把旧版附件与新版二进制混用。

系统 glibc、C++ 运行库、驱动和部分桌面库没有复制进包，实际依赖名称记录在 `bundle-audit.json` 的 `system_libraries`；这些由目标系统提供，不冒充本包内置组件。
