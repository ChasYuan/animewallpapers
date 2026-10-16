# animewallpapers

用于 yande.re／Konachan 的本地桌面图片客户端，采用 Tauri 2 + Rust、Svelte 5 + TypeScript + Vite、SQLite。当前优先本机 CachyOS／KDE／Wayland／x86_64 的阶段试用。

## 当前目标与进度

首版主线：**搜索 → 热门浏览 → 账号收藏读取 → 同步写回 → 下载**。近期目标是yande.re／本机KDE原生Release；Konachan、AppImage跨发行版／GNOME、Mac ARM64后移保留，直接设置壁纸暂缓。P1取舍及进度／工期以[TODO](TODO.md)为准。

当前可有限试用：搜索／补全／筛选、虚拟网格、低分辨率及有界Sample／JPEG／静态PNG原文件高清查看、本地收藏／历史／保存搜索、预览缓存、四周期有限热门、yande.re内存只读会话与48条镜像、普通预览／API限定Sample、专用JPEG与有界JPEG／PNG原文件保存、Linux自选目录／明确记住与持久下载记录、本体单实例、快照／隔离恢复演练及持久恢复副本／Linux独立窗口、明确审阅后的下次启动选择／返回与选择失效恢复页。

下载记录达到容量上限前，可审阅并确认清理已核验完成历史；每批最多24条，图片文件与未决任务保留。

完整集合／真实失效、生产同步写回、更大高清变体／原文件／实体与跨平台目录授权、完整文件范围／大规模／掉电恢复与性能预算尚未闭环，WebView资源增长仍待解决。普通Release状态及旧搜索压缩快照限制见[试用说明](docs/TRIAL.md)；不以源码／构建通过替代整体验收。

## 后续工作从哪里开始

日常接续先读[TODO的下一轮起点](TODO.md#2-下一轮起点)，选择一项主交付，再核对第3节阻碍及对应第4节任务；当前主线受阻时按第2节转向一项独立交付。专项文档按任务读取，历史审查／日志用于追溯，不覆盖当前任务。

| 需要了解的内容 | 入口与职责 |
| --- | --- |
| 当前任务、阻碍、依赖和验收 | [TODO](TODO.md)：唯一任务清单，保留全部 M0–M5 ID；先读“下一轮起点” |
| 首版进度与剩余多久 | [阶段进度基线](TODO.md#7-首版进度与剩余工作量)：本机／长期进度条、工作量区间、假设与阻碍；每阶段按[仓库规范](AGENTS.md#阶段进度与剩余时间)更新 |
| 当前开发审查与收口风险 | [整体审查](docs/DEVELOPMENT_REVIEW.md)：源码／证据对应、P0与未决P1口径、关键前置和接续改进；当前任务仍以TODO为准 |
| 功能范围与用户决定 | [需求对照](REFERENCE_REQUIREMENTS.md)：R01–R25、当前／增强／暂缓／长期目标 |
| 真实源站能力与语义 | [源站审视](SOURCE_ADAPTER_REVIEW.md)：逐能力矩阵、契约边界和复验要求 |
| 已有验证证据 | [验证索引](docs/validation/README.md)：按领域查报告，区分模拟／真实请求／可见交互 |
| 日期与开发经过 | [开发日志](docs/DEVELOPMENT_LOG.md)，[Git记录](docs/GIT_PROGRESS.md) |
| 工具链、环境、数据与清理 | [开发基准](docs/DEVELOPMENT_BASELINE.md) |
| 模块与数据／安全约束 | [架构](docs/ARCHITECTURE.md) |
| 使用与界面 | [试用说明](docs/TRIAL.md)，[界面对齐](docs/UI_ALIGNMENT.md) |
| 专项设计 | [Konachan会话候选](docs/KONACHAN_SESSION_PLAN.md)，[收藏格式v1](docs/LOCAL_FAVORITES_FORMAT.md) |
| 旧参考与原文 | [参考资料](reference/README.md)，[整理前快照](docs/history/README.md) |

文档按事实变化更新，避免在多处维护同一状态：

| 发生变化 | 更新位置 |
| --- | --- |
| 交付状态／阻碍／下一动作、进度或工期 | TODO对应任务／第2–3节／第7节；日志简记实际检查与边界 |
| 用户范围决定、P1纳入或后移 | REFERENCE_REQUIREMENTS记录决定；TODO同步任务和估算 |
| 真实源站契约或能力证据 | SOURCE_ADAPTER_REVIEW与对应专项报告／验证索引；不覆盖旧批原始结果 |
| 模块职责、持久模型、资源或安全不变式 | ARCHITECTURE；相关任务和风险验证同步 |
| 工具链、专属路径、安装／测量操作变化 | DEVELOPMENT_BASELINE；日常检查命令变更才改本README |
| 可用入口、试用产物或数据恢复操作 | TRIAL；README只保留可用范围摘要和入口 |
| 实际提交／远端同步／CI／发行 | GIT_PROGRESS按核验结果记录；授权与本地检查不能代替远端结果 |

常规迭代只更新受影响文档；日期报告是历史证据，修正事实错误须注明依据。不要新建另一份任务清单或逐轮审查报告。

## 本机开发与试用

版本与安装边界见开发基准。已有兼容环境时无需重复安装；日常开发：

~~~bash
npm run check
npm run tauri -- dev
~~~

需要交付最新本机试用产物时：

~~~bash
npm run tauri -- build --no-bundle -- --locked --offline
bash scripts/run-trial.sh
~~~

前端独立运行使用 npm run dev；浏览器页面没有完整 Tauri IPC，不直接访问源站。新启动默认离线；切换到 yande.re → 源站实时读取 → 自动连接后访问真实数据。首次分级默认 All，选择即时生效并持久化。

试用启动器使用项目专属数据目录与进程级 NVIDIA／Xwayland 兼容变量，不改系统配置。快照包、本机运行方法、数据保留与未开放功能见试用说明；包在忽略目录，仅本机可用，未发布。

## 按改动运行检查

本地迭代先检查受影响范围；同一主交付的连续修改合并收尾，检查通过后只因新增改动、失败或疑点重跑。集成／阶段交付前完整离线回归，正式产物按场景构建。范围不明时扩大检查，不能只看文件扩展名而漏掉依赖方。

| 改动／场景 | 本地检查与扩大条件 |
| --- | --- |
| 纯文档 | 差异、事实、变更链接；不跑应用测试／构建，不扫描未变化的全仓库文档 |
| Svelte／TypeScript | `npm run check`＋受影响测试组；共享查询／DTO、持久化或 IPC 变化同时检查 Rust 与调用方；交互变化验证相关原生 GUI 流程 |
| Rust 业务逻辑 | 修改时跑相关单元／集成测试；主交付收尾保留 fmt 与严格 Clippy；跨模块、依赖或影响不明时跑完整 Rust 离线组，不固定重跑无关前端组 |
| 数据库／账号／取消／写入恢复 | 覆盖旧库升级、数据保留、身份隔离、迟到／超时／中断等受影响风险；迁移与共享存储变化跑完整 Rust 组，生产链路仍需真实场景验收 |
| 验证／测量脚本 | 改动脚本语法与相关 `test:performance`／`test:validation`；这两组测试统计／验证工具，不等于应用性能测量或 GUI 验收 |
| 构建配置／依赖／CSP／资源／权限 | 相关静态检查、完整受影响语言测试、正式构建及受影响运行路径；锁文件与工具链变化核对环境 |
| 源站契约／GUI／性能 | 新能力、相关实现变化、疑似部署变化或未满足验收时定向复验；保留日期与环境边界，不把历史结果当当前成功；不可用条件未变化时不反复探测 |
| 集成／阶段交付 | 完整前端与 Rust 离线回归；本机试用产物用普通 Release，性能／稳定性和安装包按 TODO 场景实测；各平台证据分别记录 |

前端测试组来自 [package.json](package.json)：`test:grid`、`test:search`、`test:discovery`、`test:account-check`、`test:completion`、`test:saved-search`、`test:pagination`、`test:preview`、`test:viewer`、`test:downloads`、`test:snapshots`；工具测试为 `test:performance`、`test:validation`。按依赖选择，不默认逐项全跑。完整 CI 清单见 [check.yml](.github/workflows/check.yml)，Linux／Mac 的离线检查和原生构建保留。

~~~bash
# Rust 主交付收尾；完整回归去掉测试过滤，包含单元与集成目标：
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
# GTK3兼容安全补丁：来源完整性与Linux优化回归
python3 scripts/verify_vendor.py
npm run rust -- test --release --locked --offline --manifest-path src-tauri/Cargo.toml --test glib_variant
# 账号集合修改时可先跑这组；不是完整回归的替代：
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml --test account_collections
~~~

前端与 Rust 检查可并行，共享 Cargo target 的命令顺序执行。复用现有工具、依赖与增量缓存；首次安装、缺依赖、可见冒烟／性能测量按开发基准与对应报告操作。Tauri 配置的 `beforeBuildCommand` 已执行 `npm run build`，同一构建流程不再提前重复执行；不将 `smoke-test` 构建交作普通试用。

依赖许可证声明清单按锁文件及实际包清单离线生成；当前记录见[依赖清单](docs/DEPENDENCY_LICENSES.md)、[许可原文归档与缺项](docs/DEPENDENCY_LICENSE_TEXTS.md)，原图标／新增解码依赖声明见[第三方声明](docs/THIRD_PARTY_NOTICES.md)。生成命令：

~~~bash
npm run rust -- metadata --locked --offline --all-features --filter-platform x86_64-unknown-linux-gnu --format-version 1 --manifest-path src-tauri/Cargo.toml > .tools/runtime/license-metadata-security-vendor-2026-10-16.json
python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/license-metadata-security-vendor-2026-10-16.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata-security-vendor-2026-10-16.json
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata-security-vendor-2026-10-16.json --check
~~~

### 一项主交付的执行节奏

1. 开始时核对工作区、TODO 当前任务和相关实现，说明交付与风险；未变化的历史、远端和环境信息复用已有记录，不把重新搜集资料当作前置步骤。
2. 连续实现期间先用相关测试定位问题；修复失败后重跑失败组及受影响依赖方。代码仍在变化时不反复执行整套收尾检查；前端与 Rust 的独立检查可并行，避免共享 Cargo target 争锁。
3. 主交付收尾按上表完成静态检查、风险回归和必要验收，简记实际结果与未验范围；只有进入集成／阶段交付时才运行完整离线回归并按需要准备普通 Release。相关性能改动仍及时测量。
4. 阶段／主交付结束报告本机与长期目标进度条、变化依据、剩余工作量区间／置信度及影响工期的阻碍；更新TODO第7节基线，日志简记当时估算。小修沿用最近基线，文档整理不提升功能进度。

复用结果须说明其覆盖的代码／配置与环境范围，不能用修改前的通过结果证明修改后的受影响行为。新增测试优先覆盖可观察的失败、边界和恢复，不为低风险文案或实现细节机械增加测试。常规迭代不生成试用包、二进制摘要或全仓库链接报告；交付产物与专项验收再保留对应证据。

## 协作与维护

开发前读本仓库 AGENTS.md、README、TODO，再按任务读取相关章节；连续任务复用未变化的上下文。收尾仅更新变化的 TODO 摘要／缺口／下一步，日志简记改动、检查及限制；常规离线检查不另建报告，真实契约、GUI／性能／平台或复杂恢复证据按需写报告并登记索引。范围变化更新需求对照，契约变化更新源站审视；README仅在入口、可用范围或命令变化时更新，同一结果不在多份文档重复展开。提交、推送、合并和公开发行按现有授权规则执行，实际Git操作及本地／远端对应关系在Git记录中维护。
