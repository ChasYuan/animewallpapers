# 第三方依赖声明

## 当前 1.0.18 跨平台基线（2026-12-27）

当前统一 Electron 43.8.6＋Svelte 5＋Rust worker 覆盖 **Linux x86_64（AppImage）与 Windows x86_64（单文件便携 EXE）**，无 Tauri／WebKit／GTK／DOM 解析器或 MPL 本地补丁。离线许可声明与原文归档合并双目标 Cargo 解析并集（145 条，含 Windows 目标的 `windows-sys 0.61.2` 与 `windows-link 0.2.1`）与 npm 锁全部条目（73 条），共 218 条：190 条本地许可原文、1 条上游证明补充、2 条既有已安装缺独立原文、25 条未安装可选包仅锁证据（详见[依赖清单](DEPENDENCY_LICENSES.md)与[原文归档](DEPENDENCY_LICENSE_TEXTS.md)）。

双平台打包产物均随运行时保留 Electron 原档案 `LICENSE`／Chromium 声明，系统动态库／Windows 系统运行库不随包复制。仓库已公开可见，应用自有代码继续按[保留版权说明](APPLICATION_LICENSE.md)保留所有权利（All Rights Reserved），图标 ISC 许可仅覆盖图标本身；下方较早日期段落保留对应历史产物范围。

## 历史记录：1.0.4 普通 Release（2026-11-05）

当前Electron＋Rust worker已退出Tauri／WebKit／GTK／dom_query及其专属依赖，Linux Cargo闭包143条、npm锁73条。许可原文已随新锁重新生成；rolldown来源／发布证明使用既有项目专属TUF缓存离线重新验签并保存新回执，没有联网或修改共享工具。原文覆盖188条本地、1条上游补充；2条既有已安装缺独立原文、25条未安装包仅锁证据继续明确保留。

新worker不再链接项目内glib补丁或MPL解析器；当前随包源码材料按清单说明没有该类依赖，旧包的MPL／glib源码补充与许可原件独立保留。Electron原档案LICENSE／Chromium声明仍随运行时保留，系统动态库只记录、不复制。当前为本机私有普通Release，应用及图标许可范围不扩大；下方AppImage与较早日期段落保留对应历史产物范围。

## AppImage 1.0.1 的范围

本版本采用 Ubuntu 22.04 构建基线与 GTK 3.24.52 的 `tracker3=false` 配置，独立核对最终 AppDir；不复用下文所述 CachyOS 系统运行库清单。TinySPARQL 的历史声明冲突没有被重新解释：发行方案通过不包含该库及其 Tracker 适配器避开这条依赖链。最终交付事实、哈希与通过的检查以 `releases/1.0.1/manifest.json` 和随包审计为准。

随包许可文件保留各 Ubuntu 包的版权原文及其引用的通用许可正文。对应源包包含上游档案、`.dsc` 和发行版补丁；另附定制 GTK、AppImage 运行时及其静态依赖、五个 MPL Rust 包和 glib 补丁树。库替换与重建方法见交付目录说明。应用自有代码仍按 [保留版权说明](APPLICATION_LICENSE.md) 管理；第三方组件继续适用各自许可。

下文为历史调查及各依赖引入记录，保留原有证据边界，不能用旧包的缺项或通过结果替代新版本的实际审计。

## 历史记录

2026-10-28补充[当前源码前端范围](validation/frontend-bundle-2026-10-20.json)：`--frontend-only`在内存重建并核对现有三份dist字节，绑定全部src／index／配置与锁，不执行或绑定旧普通程序。当前运行模块只有Svelte5.57.2与Tauri API2.12.2，is-reference3.0.3／locate-character3.0.0未进入该图；两项独立原文缺项仍保留，最终候选须重新绑定，不能沿用旧N包或本份源码报告直接放行原生包。

同日[本机系统许可范围审视](validation/native-license-scope-2026-10-28.json)核对既有运行库清单中28项缺独立原文的包版本／声明／文件清单；26项可找到发行版`licenses`包提供的9份共享SPDX正文，另两项仍使用旧许可名。这些共享正文仅作为审视参考，未填充包自身原文缺口、替项目选择OR分支或复制系统库。TinySPARQL3.12.0官方源码与官方摘要一致、安装头文件与源码同字节；总COPYING称库为LGPL，而部分纳入构建的源码头仍为GPL，与包声明一并保留待处理。没有据一份概述覆盖另一份声明，也没有改变应用保留版权决定或宣称完整发行义务已满足。

28日晚定向核对进一步确认：现有普通程序的ELF依赖为GTK3，系统GTK3再依赖TinySPARQL；已安装TinySPARQL库与本机缓存的3.12.0-1发行包原字节一致。官方发布源码将带GPL声明的`tracker-collation.c`列入库私有静态目标，再由共享库整体链接；SQLite接口直接引用其标题排序回调。另两份终端工具源码仅找到CLI／测试及自身引用，不能只因进入公共静态源列表就断言最终库保留了该对象。此处是源码构建／调用链与现有ELF的限定证据，没有重建发行库或取得链接图，不能据此判定应用整体适用哪一许可。GNOME [3.12.0官方API文档](https://gnome.pages.gitlab.gnome.org/tinysparql/)显示的`GPL-2.1-or-later`与发布档案的文档配置同字节字段相符，也没有解决原有声明冲突。正式分发适用结论继续未决，需权威源码级澄清或另经审视的构建／分发方案；未联系维护者、改许可、替换宿主库或构建新包。[定向证据](validation/native-license-scope-2026-10-28.json)的`build_scope_followup`明确绑定的是旧于当前源码的普通程序，不冒充最终候选。

28日晚另完成**未采用的隔离构建原型**：官方校验相符的GTK3.24.52原始树4832份文件与发布档案字节一致，以源码已有`tracker3=false`构建，保留X11／Wayland。最终目标未编译Tracker3适配源码，原有GDBus客户端仍在；本次静态闭包和应用／WebKit子进程初始化记录未观察到TinySPARQL。旧系统库、普通程序和发行包不变，原型的GTK源码COPYING及完整原档案保留；这不构成整个GTK源码或其余系统依赖的许可放行，也未填补28项已安装包的原文缺口。两个后端各77项合成下载检查只证明这一限定流程的技术可行性；尚需本地数据／模块／实体目录选择／输入法／重定位及候选分发材料审视。[同一证据](validation/native-license-scope-2026-10-28.json)的`trackerless_gtk_prototype`绑定来源、生成配置、ELF、加载器与测试副本，复现／清理边界见[开发基准](DEVELOPMENT_BASELINE.md#gtk隔离构建原型2026-10-28)。

2026-10-21追加[离线第三方源码补充](validation/third-party-sources-2026-10-21.json)：早批128成员的selectors／glib独立补充原件保留；本批扩展为当前Linux清单中5个声明MPL-2.0的原始源包（cssparser0.37.0、cssparser-macros0.7.1、dtoa-short0.3.5、option-ext0.2.0、selectors0.38.0）、glib0.18.5已验证的项目内补丁树和原声明。132个普通成员逐项核对、两次归档字节一致，锁／清单／每份原包绑定；新打包工具自动内置该补充及JSON清单，已交付旧包不改写，实际新包以TRIAL和manifest为准。不含应用自有源码，不替代其他依赖／系统库或完整发行审视。两个MIT原文缺项保留。

2026-10-20追加[普通N包对应前端模块图](validation/frontend-bundle-2026-10-20.json)：内存重建与现有三份`dist`逐字节相同，记录149个模块条目、`@tauri-apps/api`2.12.2与Svelte5.57.2，以及单独列出的Vite模块预加载虚拟代码。is-reference与locate-character未出现在本批npm模块图；两个独立原文缺项仍保留，不能据此宣称补齐全部许可或完成原生／系统库发行审视。此报告限定该批构建，旧N包原件不改写，后续包可纳入该说明。

2026-10-19补充selectors0.38.0：安装源码与[固定提交的声明](https://github.com/servo/stylo/blob/572ecba2d1600e7c3d490586692a209faf703baa/selectors/lib.rs)逐字节一致，明确引用MPL2.0官方正文；已归档[原声明](licenses/upstream/selectors-0.38.0-lib.rs.txt)及[Mozilla原文](licenses/upstream/mozilla-MPL-2.0.txt)，正文也收入随包许可合集。该包对应源码可从[固定上游目录](https://github.com/servo/stylo/tree/572ecba2d1600e7c3d490586692a209faf703baa/selectors)与crates.io的selectors0.38.0包取得；此处提供来源与原文，不表示全部发行义务已经完成。其余已安装缺原文为is-reference3.0.3与locate-character3.0.0，当前完整状态以[归档索引](DEPENDENCY_LICENSE_TEXTS.md)为准。

2026-10-16安全整改：rustls锁定0.23.46，原许可归档随当前清单更新。GTK3使用的glib0.18.5以[项目内副本](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/backend/vendor/README.md)回移上游RUSTSEC-2024-0429两行修复；保留原MIT [LICENSE](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/backend/vendor/glib/LICENSE)与[COPYRIGHT](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/backend/vendor/glib/COPYRIGHT)，来源／改动清单和离线核对随仓库维护。此项不改变其余依赖的许可选择。

2026-10-12预览保存交付新增的直接／传递依赖。选择下表所列许可，原声明全文保留；不代表已有全部依赖的发行许可审视已完成。

2026-10-13新增[依赖声明清单](DEPENDENCY_LICENSES.md)及[结构化记录](dependency-licenses.json)：Linux Rust闭包与npm锁条目的原声明、清单／锁摘要和证据来源；不自动选择双重许可，不替代全部原声明全文、系统库或发行审视。

2026-10-15追加[许可原文归档](DEPENDENCY_LICENSE_TEXTS.md)：380条依赖已取得本地许可／声明原文，按包保留来源并逐字节去重；已另按已安装包VCS提交补充4条上游原文，其余6条缺项与35条仅锁证据单列。该归档保留包内实际文本，未扩大下表已有许可选择；完整发行审视、系统库和其他平台仍待处理。应用自身已于2026-10-20决定[暂不公开授权、保留版权](APPLICATION_LICENSE.md)，不改变本文件所列第三方许可。

| 包／版本 | 本次采用许可／原声明 |
| --- | --- |
| image-0.25.10 | [MIT](licenses/image-0.25.10.txt) |
| moxcms-0.8.1 | [BSD-3-Clause](licenses/moxcms-0.8.1.txt) |
| pxfm-0.1.30 | [BSD-3-Clause](licenses/pxfm-0.1.30.txt) |
| zune-jpeg-0.5.15 | [MIT](licenses/zune-jpeg-0.5.15.txt) |
| zune-core-0.5.3 | [MIT](licenses/zune-core-0.5.3.txt) |
| byteorder-lite-0.1.0 | [MIT](licenses/byteorder-lite-0.1.0.txt) |
| md-5-0.10.6 | [MIT](licenses/md-5-0.10.6.txt)（上游声明MIT OR Apache-2.0） |


隔离GTK的目录选择／取消／默认恢复／重启导出补验通过；项目子进程补入已有GTK模块搜索路径后，两项KDE模块初始化、原6条提示消失，没有改变正式启动器。动态加载引入的kde-gtk-config6.8.1-1.1另列范围：两个安装模块与缓存发行包原字节一致；[KDE官方6.8.1发布摘要](https://kde.org/info/sources/source-plasma-6.8.1/)校验相符的源码中，两模块的reloader.c均声明GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL，安装包却声明LGPL-2.0-or-later。原文与构建目标一并保留，不据包概述覆盖逐文件声明，不声称重现了下游精确构建或判断最终应用许可；无联系维护者、模块打包、正式采用或宿主变更。原静态28项缺口口径不变，此新增动态模块审视另记[同一证据](validation/native-license-scope-2026-10-28.json)。

## 2026-11-03 Electron独立候选材料

本轮根据当前Cargo.lock重新生成339条Rust、86条npm依赖声明及425条原文索引；锁摘要、元数据和补充原文重新绑定。现有rolldown来源证明指向旧锁文件，本轮使用项目专属Sigstore缓存重新验证来源／发布签名，将新回执单独归档，旧回执保留未改。原文覆盖380条本地、8条匹配上游补充、2条已安装缺独立原文和35条未安装；没有将缺项改为通过。候选目录携带当前许可合集、补充原文及必要MPL／glib补丁源码，Electron原档案的LICENSE／Chromium声明随运行时保留；系统动态库仅记录依赖，不从宿主复制。图标及应用自有代码仍限现有本机个人／私有使用授权，不创建公开发行。实际材料和限制见[交付记录](validation/desktop-delivery-2026-11-03.json)。

## 1.0.2 用户指定的图标素材

Linux 标题栏、应用页眉和页签统一采用仓库 store tile（早期试用页眉曾用 store hero），来源与授权边界见 [图标记录](../backend/icons/README.md)。这些作品未附独立再分发许可，不适用旧 favicon 的 ISC 声明；公开发行前需另行确认素材授权。后续拟随包的 Secret Service 助手为 Ubuntu `libsecret-tools 0.20.5-2`，其版权原文和对应 libsecret 源包在后续打包时随发行材料提供。
