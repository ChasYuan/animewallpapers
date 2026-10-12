# animewallpapers

用于 yande.re／Konachan 的本地桌面图片客户端，采用 Tauri 2 + Rust、Svelte 5 + TypeScript + Vite、SQLite。当前优先本机 CachyOS／KDE／Wayland／x86_64 的阶段试用。

## 当前目标与进度

用户优先级（2026-10-12）：**搜索 → 热门浏览 → 账号收藏读取 → 同步写回 → 下载**。应用直接设置壁纸暂缓；AppImage 跨发行版、GNOME 和 Apple Silicon macOS 26+ 的打包／验收后移，长期目标保留。

已有 yande.re API／网页搜索、标签补全、筛选／部分排序、虚拟网格与低分辨率查看、本地收藏／历史／保存搜索、预览缓存。已提供本机原生搜索浏览试用快照。

**热门、真实源站登录／账号收藏／同步、高清加载与下载尚未开放。** Konachan 的应用接入仍受限；用户浏览器手动验证后可访问是待实测线索。下载写盘核心不等于可用下载，构建成功不等于功能验收。

## 后续工作从哪里开始

日常接续先读[TODO的下一轮起点](TODO.md#2-下一轮起点)，选择一项主交付；需要核对已有结果时查验证索引，追溯变化时查开发日志。专项文档按任务读取，不必每轮通读全部历史。

| 需要了解的内容 | 入口与职责 |
| --- | --- |
| 当前任务、阻碍、依赖和验收 | [TODO](TODO.md)：唯一任务清单，保留全部 M0–M5 ID；先读“下一轮起点” |
| 功能范围与用户决定 | [需求对照](REFERENCE_REQUIREMENTS.md)：R01–R25、当前／增强／暂缓／长期目标 |
| 真实源站能力与语义 | [源站审视](SOURCE_ADAPTER_REVIEW.md)：逐能力矩阵、契约边界和复验要求 |
| 已有验证证据 | [验证索引](docs/validation/README.md)：按领域查报告，区分模拟／真实请求／可见交互 |
| 日期与开发经过 | [开发日志](docs/DEVELOPMENT_LOG.md)，[Git记录](docs/GIT_PROGRESS.md) |
| 工具链、环境、数据与清理 | [开发基准](docs/DEVELOPMENT_BASELINE.md) |
| 模块与数据／安全约束 | [架构](docs/ARCHITECTURE.md) |
| 使用与界面 | [试用说明](docs/TRIAL.md)，[界面对齐](docs/UI_ALIGNMENT.md) |
| 专项设计 | [Konachan会话候选](docs/KONACHAN_SESSION_PLAN.md)，[收藏格式v1](docs/LOCAL_FAVORITES_FORMAT.md) |
| 旧参考与原文 | [参考资料](reference/README.md)，[整理前快照](docs/history/README.md) |

## 本机开发与试用

版本与安装边界见开发基准。已有兼容环境时无需重复安装：

~~~bash
npm run check
npm run tauri -- dev
npm run tauri -- build --no-bundle -- --locked --offline
bash scripts/run-trial.sh
~~~

前端独立运行使用 npm run dev；浏览器页面没有完整 Tauri IPC，不直接访问源站。新启动默认离线；切换到 yande.re → 源站实时读取 → 自动连接后访问真实数据。首次分级默认 All，选择即时生效并持久化。

试用启动器使用项目专属数据目录与进程级 NVIDIA／Xwayland 兼容变量，不改系统配置。快照包、本机运行方法、数据保留与未开放功能见试用说明；包在忽略目录，仅本机可用，未发布。

## 按改动运行检查

~~~bash
npm run check
npm run test:grid
npm run test:search
npm run test:completion
npm run test:saved-search
npm run test:pagination
npm run test:preview
npm run test:viewer
npm run test:performance
npm run test:validation
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle -- --locked --offline
~~~

命令来自当前 package.json 和项目脚本；纯文档整理不必重跑应用构建。首次安装、缺依赖、可见冒烟／性能测量按开发基准与对应验证报告操作；不将测试专用 smoke-test 构建交作普通试用。

2026-10-12提交／同步前复验：类型检查、全部7组前端测试、性能／验证脚本、216项Rust、fmt／严格Clippy和普通Linux Release均通过，见[Git记录](docs/GIT_PROGRESS.md)。名称／图标轮次的20项相关前端检查属于历史记录；本轮未重新验证源站或GUI。KDE最近检查记录为锁屏，可见交互待复验，当前应用与平台状态以TODO／验证索引为准。

## 协作与维护

开发前读本仓库 AGENTS.md、README、TODO，再按任务阅读专项文件。每轮结束更新TODO相关任务的状态／已有产物／剩余验收，并刷新下一任务卡；方法与结果写带日期报告、在验证索引登记，开发日志只记简短经过。范围变化更新需求对照，契约变化更新源站审视；README仅在入口、可用范围或命令变化时更新。提交、推送、合并和公开发行按现有授权规则执行，实际Git操作及本地／远端对应关系在Git记录中维护。
