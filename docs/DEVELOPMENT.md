# 开发与维护指南

更新：2026-12-27。当前源码采用统一 Electron＋原 Svelte 5＋Rust 业务核心／SQLite：Yande.re 走 Rust API；Konachan 走同 Session 隔离世界受限流式 API（含 20 MiB 专用 JPEG），仅保留验证窗口与固定本站退出清理，无业务 HTML／DOM 回退；旧 Tauri 外壳、`account-write` 特性、生产 worker 诊断探针命令及专属 smoke 入口已退役。应用介绍见[README](../README.md)，当前程序身份见[STATUS](../STATUS.md)，待办见[TODO](../TODO.md)，模块边界见[架构](ARCHITECTURE.md#当前迁移实现与兼容退出条件)。

## 文档更新与事实归属

只更新本次变化的事实，不每轮同步全部文档或新建报告。同一事实只在下表所属位置展开，其他入口用链接；历史章节标明日期与适用程序，不继续称“当前”。

| 事实 | 维护位置 |
| --- | --- |
| 当前选用程序与交付边界 | `STATUS.md`；启动与日常操作在 `docs/TRIAL.md`，完整身份在发行 manifest 或对应验证 JSON |
| 当前任务、完成条件与未验限制 | `TODO.md`；完成或用户接受后移出待办，结果简记开发日志 |
| 范围决定、接口契约、架构或操作 | 各领域原文（`REFERENCE_REQUIREMENTS.md`、`SOURCE_ADAPTER_REVIEW.md`、`docs/ARCHITECTURE.md`、`docs/KONACHAN_SESSION_PLAN.md`、`docs/UI_ALIGNMENT.md`） |
| 常规开发与检查记录 | `docs/DEVELOPMENT_LOG.md` |
| 新契约、复杂故障／恢复、实机验证 | `docs/validation/`；新增证据后运行 `python3 scripts/build_validation_index.py` 生成索引，不手改 |
| 可重复执行的仓库规则 | `AGENTS.md` |
| 版本方向与长期后移范围 | `ROADMAP.md` |

日常仅核对改动文档的差异、事实与本地链接，纯文档整理不跑应用构建。未提交的可运行交付或重要检查点使用 `scripts/snapshot_worktree.py` 保存源码身份。

## 切片与质量门槛

按用户可观察的最小功能切片推进，只补足完成该动作所需的接口、状态与恢复路径；双站同类能力沿同一调用链复用，站点差异集中在适配层。四项质量门槛复用现有测试与证据，不另建平行台账（完整功能基线见[双站功能矩阵](DEVELOPMENT_REVIEW.md#双站功能基线与迁移缺口)）：

- **功能覆盖**：对应动作在普通程序走通，双站差异有契约依据。
- **故障恢复**：覆盖取消／迟到、跨站／账号隔离、未知写入、不覆盖下载及数据迁移／恢复。
- **证据分层**：代码、离线、目标站契约、普通 GUI 分别记录，受阻标明待验，不以模拟数量替代实测。
- **交付验证**：按改动范围运行检查；仅在集中试用、构建／打包配置变化、优化产物验证或正式交付时构建普通 Release。

## 本机开发与试用

先按[环境基准](DEVELOPMENT_BASELINE.md#安装与日常运行)将 `.tools/pinned-node-bin` 加入当前命令 `PATH`，复用项目本地依赖与 Rust 工具链。日常正式包使用见[使用指南](TRIAL.md)；开发验证默认用 debug：

```bash
npm run check
npm run build:desktop:debug
DESKTOP_WORKER_BINARY="$PWD/.tools/target/debug/desktop-worker" npm run test:desktop
bash scripts/run-electron-trial.sh --debug
```

`test:desktop` 未设置 `DESKTOP_WORKER_BINARY` 时仅跑模拟测试；指定真实 worker 才覆盖双向管道、取消／迟到、站点隔离、存储与进程回收。需要完整前端与工具回归时运行 `npm run check:offline`（可搭配同一变量）。

### Electron网页迁移入口

标题保留以兼容旧链接。模块地图与安全边界统一见[架构](ARCHITECTURE.md)。

| 入口／产物 | 用途与边界 |
| --- | --- |
| `npm run build:desktop:debug` | `.tools/electron-debug-ui/`＋debug worker；日常管道与源码集成 |
| `npm run build:desktop` | `.tools/electron-ui/`＋普通 Release worker；用于集中试用、优化产物验证或交付 |
| `bash scripts/run-electron-trial.sh [--debug]` | 依赖本机 `/usr/lib/electron43/electron`；支持 `--encrypted-runtime`、`--konachan-read-only` |
| 随包目录／AppImage／Windows 单文件便携 EXE | 自带锁定 Electron 43.8.6（均翻转 `EnableCookieEncryption` fuse），不依赖全局 Electron／Node；Linux 仍依赖 `native-requirements.txt` 系统库与 `secret-tool`，Windows 经 `scripts/package_windows.py` 封装原生 `portable-launcher` 与加密运行时，输出免安装单文件 `animewallpapers-<版本>-win32-x64-portable.exe`（首次校验释放至 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.portable-runtime\`、二次秒开），并使用 Credential Manager 与 DPAPI/App-Bound |

两个构建入口成功后分别写入 `.tools/desktop-build-<profile>.json`，绑定前端、宿主、Rust 源码与实际 worker 身份（版本、SHA-256、字节数）；单独运行 Vite／Cargo 不会更新清单。准备独立目录包示例（目标目录须尚不存在）：

```bash
npm run build:desktop
python3 scripts/package_desktop.py --output .tools/desktop-packages/animewallpapers-next-trial
cd .tools/desktop-packages/animewallpapers-next-trial && sha256sum -c SHA256SUMS && ./animewallpapers
```

### 数据隔离与诊断开关

- 源码入口数据在 `.tools/electron-d1/{data,profile}`，debug／Release 共用，启动前关闭其他实例；Linux 随包版使用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，Windows 便携版使用 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\`（正常退出旧版后直接运行新版便携 EXE 即可无损延续原数据，并自动回收旧运行时缓存）。源码与随包数据彼此独立，业务快照不含浏览器 profile 或系统凭据。
- `ANIMEWALLPAPER_DESKTOP_TIMINGS=1`：输出启动布局／worker 耗时（`desktop_startup_timing`）、下载读取计数（`desktop_download_read`，最多 60 条）与 K 会话分类计时，均不记录 URL、账号、Cookie 或正文。
- `ANIMEWALLPAPER_SYSTEM_TITLEBAR=1`：临时回退系统标题栏。
- 主界面首次收到网格预览就绪时记录 Performance mark `anime:first-grid-preview`。

## 按改动运行检查

本地先验证受影响范围；共享接口、迁移、依赖、跨模块集成或正式发布前跑完整离线回归。

| 改动／场景 | 本地检查与扩大条件 |
| --- | --- |
| 纯文档 | 差异、事实与本地链接；不跑应用测试或构建 |
| Svelte／TypeScript | `npm run check`＋受影响测试组；共享 DTO／持久化／IPC 变更联动查 Rust 与调用方 |
| Rust 业务逻辑 | 相关单元／集成测试；收尾保留 `fmt` 与严格 `clippy`；跨模块或依赖变化跑完整 Rust 离线测试 |
| Electron 宿主／Session API／安全策略 | 扩展宿主与契约组，覆盖双站隔离、发送者／frame／来源拒绝、退出与背压；协议变化做完整离线回归 |
| 持久会话／数据库／下载／恢复 | 覆盖旧库升级、数据保留、身份隔离、迟到／超时／撤权；生产路径另需实机确认 |
| 验证／打包脚本 | 脚本语法与相关 `test:validation`／`test:appimage`／`test:desktop-delivery` |
| 跨模块集成／正式发行 | 完整离线回归＋Rust 默认及全特性测试＋实际 worker 管道＋上一正式版升级回归＋普通 Release 与产物校验 |

测试组定义统一在 [package.json](../package.json)，CI（`.github/workflows/check.yml`，并行运行 `ubuntu-24.04` 与 `windows-2022`，仅使用标准库 Python）调用同一入口；发版流水线（`.github/workflows/release.yml`）并行产出 Linux AppImage 与 Windows 单文件便携 EXE（双平台均执行上一发行版跨版本 worker 升级回归）并统一核验 `SHA256SUMS` 与资产摘要后发布：

```bash
# 前端与工具离线回归（支持 --list / frontend / tools）
npm run check:offline

# 仅重编译 debug worker 并跑真实桌面管道
npm run rust -- build --locked --offline --manifest-path backend/Cargo.toml --bin desktop-worker
DESKTOP_WORKER_BINARY="$PWD/.tools/target/debug/desktop-worker" npm run test:desktop

# Rust 静态检查与离线测试（共享 target，顺序执行）
npm run rust -- fmt --check --manifest-path backend/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path backend/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path backend/Cargo.toml
npm run rust -- test --locked --offline --manifest-path backend/Cargo.toml --all-features
```

说明：
- 默认 worker 的 K 评分写回由 `ANIMEWALLPAPER_K_API_WRITE` 控制（源码启动器默认 1，`--konachan-read-only` 设 0）；`scripts/konachan-product-vote.test.cjs` 在设置 `DESKTOP_WORKER_BINARY` 时随 `test:desktop` 执行。
- AppImage 封装流程见[scripts/appimage/README.md](../scripts/appimage/README.md)，已发布版本目录见 `releases/`（保持冻结）。

## 许可、材料与依赖核对

依赖声明按锁文件离线生成，结果保存在[依赖清单](DEPENDENCY_LICENSES.md)、[原文归档](DEPENDENCY_LICENSE_TEXTS.md)与[第三方声明](THIRD_PARTY_NOTICES.md)，打包时由 `scripts/package_materials.py` 校验摘要：

```bash
npm run rust -- metadata --locked --offline --all-features --filter-platform x86_64-unknown-linux-gnu --format-version 1 --manifest-path backend/Cargo.toml > .tools/runtime/license-metadata-linux.json
npm run rust -- metadata --locked --offline --all-features --filter-platform x86_64-pc-windows-msvc --format-version 1 --manifest-path backend/Cargo.toml > .tools/runtime/license-metadata-windows.json
python3 scripts/collect_licenses.py \
  --cargo-metadata .tools/runtime/license-metadata-linux.json \
  --cargo-metadata .tools/runtime/license-metadata-windows.json
python3 scripts/collect_license_texts.py \
  --cargo-metadata .tools/runtime/license-metadata-linux.json \
  --cargo-metadata .tools/runtime/license-metadata-windows.json
python3 scripts/collect_licenses.py \
  --cargo-metadata .tools/runtime/license-metadata-linux.json \
  --cargo-metadata .tools/runtime/license-metadata-windows.json --check
python3 scripts/collect_license_texts.py \
  --cargo-metadata .tools/runtime/license-metadata-linux.json \
  --cargo-metadata .tools/runtime/license-metadata-windows.json --check --portable
```

前端产物依赖范围审计（先运行 `npm run build` 生成 `dist`）：

```bash
node scripts/audit_frontend_bundle.mjs --output .tools/runtime/frontend-bundle-audit-local-01 --frontend-only
```

当前依赖闭包无 Tauri／WebKit／GTK／DOM 解析器或 MPL 本地补丁，可用 `bash scripts/project-env.sh cargo tree --offline --manifest-path backend/Cargo.toml --edges normal,build` 核对。
