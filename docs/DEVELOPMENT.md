# 开发与维护指南

应用介绍与正式版启动见 [README](../README.md)。本页保存开发、验证与文档维护约定。

## 文档更新与事实归属

只更新本次变化的事实，不要求每轮同步全部文档或新建报告。

| 事实 | 维护位置 |
| --- | --- |
| 当前选用程序与交付边界 | STATUS；启动操作在TRIAL，完整身份在发行manifest或对应候选验证记录，不互相冒用 |
| 当前任务、优先级、完成条件与未验限制 | TODO；完成或用户接受后移出当前任务，结果与证据范围简记开发日志 |
| 范围决定、接口契约、架构或使用方法 | 各领域原文；按需更新，不复制到多个入口 |
| 常规检查 | 开发日志简记实际结果与限制 |
| 新契约、复杂故障／恢复、实机验证 | 领域证据；有新增证据时运行 `python3 scripts/build_validation_index.py` |
| 可重复执行的开发规则 | 仓库 AGENTS |
| 版本方向与依赖顺序 | ROADMAP；不复制当前待办或声称能力已开放 |
| 当前接入方案与停止条件 | KONACHAN_SESSION_PLAN；旧路线比较归history，当前不重复列为可选后端 |

旧记录保留当时事实，不作为当前任务或强制流程。`scripts/check_doc_preservation.py` 仅核对 2026-10-28 的固定历史快照，不是后续通用门禁。日常只检查改动文档的链接、事实与差异；纯文档不强制全仓快照。未提交的可运行交付／重要恢复检查点使用 `scripts/snapshot_worktree.py` 保存源码身份。

## 本机开发与试用

调整站点路线时区分官方说明、源码实现、离线／原生模拟、目标站与实际包反馈；保留成功程序及失败实验身份。当前保留Tauri主界面、yande.re链路与Konachan隔离Electron角色，暂不迁移统一外壳。功能与交付按[TODO](../TODO.md#当前待办)推进，不等待额外长期采样或自然挑战。跨平台分别验证主界面和网页角色，不外推已有结果。路线方法见[会话方案](KONACHAN_SESSION_PLAN.md#后续验证与停止条件)。

先按[开发基准](DEVELOPMENT_BASELINE.md#安装与日常运行)把 `.tools/pinned-node-bin` 加入当前 shell 的 PATH；已有兼容环境时无需重复安装。

~~~bash
npm run check
npm run tauri -- dev
~~~

需要交付最新本机试用产物时（按关键节点，不每轮出包）：

~~~bash
npm run tauri -- build --no-bundle -- --locked --offline
bash scripts/run-trial.sh
~~~

启动器对应用启用 `GDK_BACKEND=x11`、`WEBKIT_DISABLE_DMABUF_RENDERER=1`，不改系统配置；试用数据在 `.tools/trial-data/{data,config,cache}`，与日常数据隔离。系统打开图片／目录／网页时恢复启动器隔离前的桌面环境，使外部程序沿用原配置与主题。包体身份与当前可用入口见 [TRIAL](TRIAL.md) 和 [STATUS](../STATUS.md)。

## 按改动运行检查

本地迭代先检查受影响范围；同一主交付的连续修改合并收尾，只在新增改动、失败或疑点时重跑。共享接口、迁移、依赖、跨模块集成或正式发布前运行完整离线回归；小步试用按影响范围检查。

| 改动／场景 | 本地检查与扩大条件 |
| --- | --- |
| 纯文档 | 差异、事实、链接；不跑应用测试／构建，不扫描未变化的全仓库文档 |
| Svelte／TypeScript | `npm run check`＋受影响测试组；共享查询／DTO、持久化或 IPC 变化同时检查 Rust 与调用方；交互变化验证相关原生 GUI 流程 |
| Rust 业务逻辑 | 修改时跑相关单元／集成测试；收尾保留 fmt 与严格 Clippy；跨模块、依赖或影响不明时跑完整 Rust 离线组 |
| Konachan网页宿主／提取脚本 | `npm run test:konachan-host`＋相关Rust契约测试；协议／DOM／导航／窗口变化定向验证受影响的原生路径，必要时用`python3 scripts/konachan_native_host_trial.py --local`；新能力仍需对应源站契约，保留成功基线 |
| 数据库／账号／取消／写入恢复 | 覆盖旧库升级、数据保留、身份隔离、迟到／超时／中断等受影响风险；生产链路仍需真实场景验收 |
| 验证／测量脚本 | 改动脚本语法与相关 `test:performance`／`test:validation`；这两组是工具测试，不等于应用性能或 GUI 验收 |
| 构建配置／依赖／CSP／资源／权限 | 静态检查、完整受影响语言测试、正式构建及受影响运行路径 |
| 源站契约／GUI／性能 | 新能力、相关实现变化、疑似部署变化或未满足验收时定向复验；条件未变化不反复探测 |
| 跨模块集成／正式候选 | 完整前端与 Rust 离线回归；写回覆盖默认和实际启用的特性配置；本机试用产物用普通 Release。纯文档阶段仍按首行，不触发应用回归 |

测试组只在 [package.json](../package.json) 维护；完整前端／工具检查用统一入口，CI 也调用它。

~~~bash
npm run check:offline -- --list # 只列计划
npm run check:offline           # 类型检查＋全部前端／工具组
npm run check:offline -- frontend
npm run check:offline -- tools
~~~

此入口不含 Rust、构建、真实源站或 GUI 验收。需要完整回归时同时运行 Rust 检查：

~~~bash
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
# 写回集成／候选还需覆盖受控与诊断特性；仍是离线测试，不授权真实发送
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --all-features
# GTK3 兼容补丁与账号集合定向检查
python3 scripts/verify_vendor.py
npm run rust -- test --release --locked --offline --manifest-path src-tauri/Cargo.toml --test glib_variant
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --test account_collections
~~~

前端与 Rust 检查可并行；共享 Cargo target 的命令顺序执行。Tauri 的 `beforeBuildCommand` 已执行 `npm run build`，不重复执行；`smoke-test` 构建不得交作普通试用。

### 关键节点构建与打包验证

普通 Release、阶段包归档与安装／升级验证按需触发，不在每轮修改或主交付结束时自动执行。

| 节点 | 最小必要验证 |
| --- | --- |
| 日常功能／界面小步、文档、测试脚本 | 类型／静态检查与相关测试；交互变化按需定向 GUI 验证，不默认构建或打包 |
| 一批功能可集中试用且用户可参与 | 合并后准备一个普通 Release 及必要阶段包，验证变化的端到端路径 |
| 原生依赖、构建配置、权限／资源加载变化 | 构建普通 Release 并验证受影响启动／运行路径，不默认整套归档 |
| 启动器、包材料、安装路径、升级／恢复链路变化 | 相关打包工具回归；只补受影响的包核验或隔离升级／恢复 |
| 正式候选版／发行前 | 冻结候选、完整离线回归、普通 Release 与产物核验、当前支持范围的启动／升级／恢复与真实日常验收 |

本机 `.tools/ordinary/<阶段>/` 的可执行文件统一命名 `anime-wallpaper`，`binary.sha256` 须校验同一文件。`package_trial.py` 导出归档中的 `animewallpapers` 是另一种布局，不能直接作为 ordinary 激活目录。试用入口须验证备份、激活、实际启动与回退链路，不能只验证二进制单独启动。

一次试用交付提供一个普通程序／必要归档、一个启动入口、可用范围和限制、数据位置及恢复说明；身份登记 manifest，操作说明复用 TRIAL。受控写回材料与smoke程序不交作日常版本。本机试用不替代其他平台或真实账号验收，后移能力不自动成为当前前置。

Konachan当前试用依赖本机Electron43；正式交付需单独落实该角色的运行时、版本、依赖／沙箱、许可来源与更新方式。复用现有隔离AppImage流程，不以宿主程序启动成功替代包内宿主验收，不为此迁移整个应用。分发方案可以先明确、最终包在功能收尾后验收，期间继续推进独立功能。

## 许可、材料与第三方来源

依赖声明按锁文件离线生成，当前记录见[依赖清单](DEPENDENCY_LICENSES.md)、[原文归档与缺项](DEPENDENCY_LICENSE_TEXTS.md)与[第三方声明](THIRD_PARTY_NOTICES.md)。

~~~bash
npm run rust -- metadata --locked --offline --all-features --filter-platform x86_64-unknown-linux-gnu --format-version 1 --manifest-path src-tauri/Cargo.toml > .tools/runtime/license-metadata.json
python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/license-metadata.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata.json --check
~~~

前端依赖范围核对（保留该次构建的 `dist`）：

~~~bash
node scripts/audit_frontend_bundle.mjs --binary .tools/target/release/anime-wallpaper --output .tools/runtime/frontend-bundle-audit-local-01
~~~

限定 MPL-2.0 锁源补充可运行 `python3 scripts/package_third_party_sources.py --output .tools/runtime/third-party-sources-local-01`；新本机阶段包自动收录同一补充与 JSON 清单。系统许可原件补充见 `python3 scripts/package_system_license_texts.py --help`；相关材料、范围和缺口见[证据](validation/native-license-scope-2026-10-28.json)。
