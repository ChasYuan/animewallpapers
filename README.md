<div align="center">

<img src="backend/icons/128x128@2x.png" alt="animewallpapers" width="92" height="92" />

# animewallpapers

**面向 Linux 与 Windows 桌面的 Yande.re &amp; Konachan 双站动漫壁纸图库**

从标签发现到高清细看，从本地收藏到流式原图下载，把喜欢的作品安心留在手边。

<p>
  <a href="https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.18"><img alt="Release v1.0.18" src="https://img.shields.io/badge/release-v1.0.18-3d78b2?style=flat-square" /></a>
  <img alt="Platform Linux & Windows x86_64" src="https://img.shields.io/badge/platform-Linux%20AppImage%20%7C%20Windows%20Portable%20EXE-4b6b8a?style=flat-square" />
  <img alt="Stack Electron · Svelte 5 · Rust · SQLite" src="https://img.shields.io/badge/stack-Electron%20%C2%B7%20Svelte%205%20%C2%B7%20Rust%20%C2%B7%20SQLite-2c4d6e?style=flat-square" />
</p>

<p>
  <a href="https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.18"><strong>下载 v1.0.18</strong></a>
  &nbsp;·&nbsp;
  <a href="#核心功能">核心功能</a>
  &nbsp;·&nbsp;
  <a href="#快捷键速查">快捷键</a>
  &nbsp;·&nbsp;
  <a href="#快速开始">快速开始</a>
  &nbsp;·&nbsp;
  <a href="#架构与安全设计">架构设计</a>
  &nbsp;·&nbsp;
  <a href="CHANGELOG.md">更新记录</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/product-overview-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/product-overview.svg" />
  <img alt="animewallpapers 新拟物界面示意" src="docs/images/product-overview.svg" width="100%" />
</picture>

</div>

---

## 项目简介

**animewallpapers** 是一款专为 Linux 桌面（重点适配 CachyOS／KDE 与高刷大屏）打造的开源风格个人动漫壁纸浏览与收藏客户端。它将 **Yande.re** 与 **Konachan** 统一收进同一个轻快、克制的原生感桌面应用，采用柔和的雾蓝／墨蓝左上光源新拟物界面，并由独立隔离的 **Rust 业务核心 + SQLite** 承担全部数据契约、缓存、流式下载与凭据隔离。

相比在浏览器里多标签跳转、频繁遭遇站点验证弹窗或散落管理下载文件，animewallpapers 让你在一个地方完成 **检索 → 细看 → 收藏 → 评分 → 原图保存** 的完整日常动线。

---

## 核心功能

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>双站发现与结构化检索</h3>
      <p>随时在 <strong>Yande.re</strong> 与 <strong>Konachan</strong> 之间切换，两站请求与会话互不阻塞。支持标签实时补全、标签类别着色（画师／角色／作品／元信息）、热门时段（日／周／月／年）与随机探索。</p>
      <p>提供分辨率、画面比例、总评分、排除标签与全局内容分级（<code>All</code>／<code>Safe</code>／<code>Questionable</code>／<code>Explicit</code>）的结构化组合筛选，搜索框与筛选面板双向同步，发现结果 5 分钟内自动复用。</p>
    </td>
    <td width="50%" valign="top">
      <h3>高刷虚拟网格与沉浸看图</h3>
      <p>紧凑虚拟滚动网格针对 4K 高刷新率桌面调优，图卡下方对齐呈现尺寸、总分与中文分级徽标，离屏资源自动释放。</p>
      <p>详情页按需加载高清预览／JPEG／原图，支持按钮与双击 <strong>100% ↔ 200%</strong> 平滑缩放、滚轮与拖拽零延迟跟手、切换清晰度保留缩放位置、后续最多 3 张低优先级预取，并可在主图库、本地收藏和浏览历史中页内连续翻图。</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>本地图库与跨设备整理</h3>
      <p>内置独立的 <strong>本地收藏</strong>、<strong>我的标签</strong>（单个常用标签与组合筛选书签，可设为主页默认检索）、<strong>搜索历史</strong> 与 <strong>图片查看历史</strong>。</p>
      <p>支持将本地收藏导出为结构化 JSON 并在审阅确认后无损合并导入；本地收藏始终独立于源站账号，退出登录或取消源站收藏不会误删本地记录或已下载文件。</p>
    </td>
    <td width="50%" valign="top">
      <h3>流式原图下载与可靠恢复</h3>
      <p>详情页常显全部可用画质（预览／Sample／JPEG／原图）及精确尺寸和体积，支持自定义并记住保存目录。</p>
      <p>大于 4 MiB 的原图（最高 100 MiB）采用 <strong>64 KiB 分块流式直写 <code>.part</code></strong> 与单遍 MD5 + SHA-256 校验，通过 <code>publish_no_replace</code> 原子发布，绝不覆盖已有同名文件；支持并发控制、随时取消／重试、重启流式完整性复验以及数据库快照与独立恢复副本。</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>双站独立账号与 Konachan 加密持久会话</h3>
      <p>两站账号、Cookie 与权限彻底隔离。勾选「记住登录」后，凭据仅通过系统密钥环（Secret Service／<code>secret-tool</code>）保存，不进入明文配置、业务库或日志。</p>
      <p>Konachan 在通过 <code>os_crypt_async</code> 真系统密钥环（<code>v11</code>）加密门控时保留受控持久会话，重开应用后通过隐藏窗口静默预热直通，不再每次重启反复弹窗验证（弱后端自动退回内存模式）。详情页支持 0–3 星源站评分直写（3 星对应源站收藏）与权威回读确认。</p>
    </td>
    <td width="50%" valign="top">
      <h3>新拟物视觉与无障碍细节</h3>
      <p>内置 <strong>跟随系统／浅色雾蓝／深色墨蓝</strong> 三档主题、<strong>紧凑／标准／宽松</strong> 三档网格密度、可开关的局部玻璃磨砂与细腻的物理按键阻尼动效。</p>
      <p>完整适配高 DPI 缩放、窄窗口与键盘焦点回落，严格遵循系统 <code>prefers-reduced-motion</code>、<code>prefers-reduced-transparency</code> 与 <code>forced-colors</code> 偏好。</p>
    </td>
  </tr>
</table>

---

## 快捷键速查

| 场景 | 快捷键 | 说明 |
| --- | --- | --- |
| 主界面 | `/` 或 `Ctrl + K` | 聚焦并全选搜索框 |
| 主界面 | `Alt + ←` / `Alt + →` | 浏览历史后退 / 前进 |
| 详情看图 | `←` / `→` 或 `A` / `D` | 上一张 / 下一张（支持主图库、本地收藏、浏览历史） |
| 详情看图 | `+` / `-` / `0` / 左键双击 | 放大 / 缩小 / 重置 / 100% ↔ 200% 平滑切换 |
| 详情看图 | `Shift + 方向键` | 平移已放大的画面 |
| 详情看图 | `F` | 加入或移除本地收藏 |
| 详情看图 | `S` 或 `↓` | 源站 3 星收藏快捷同步 |
| 详情看图 | `Esc` | 关闭详情并将焦点归位至原列表条目 |

---

## 架构与安全设计

界面呈现、受限会话传输与核心业务彻底解耦：双站常规读写全部经已核验 API 完成，不回退业务 HTML／DOM 解析；Electron 关闭远端 Node 集成并启用沙箱与上下文隔离，Rust 业务核心经有界私有管道独立运行。

```mermaid
flowchart LR
    UI["Svelte 5 + TypeScript — 新拟物界面 / 虚拟网格 / 高清看图"]
    Host["Electron 43.8.6 主进程 — 安全 IPC / 预览流 / Konachan 加密会话"]
    Worker["Rust 业务核心 desktop-worker — 查询契约 / 调度 / 流式下载"]
    Data["本地隔离存储 — SQLite Schema 23 / 磁盘缓存 / 系统密钥环"]

    UI <-->|"有界 JSON IPC 与预览流"| Host
    Host <-->|"定长二进制帧私有管道"| Worker
    Worker <-->|"短事务 / .part 流式落盘 / secret-tool"| Data
```

- **性能与低内存**：预览与高清共享有界网络槽与 1–100 GiB 磁盘缓存；>4 MiB 大图流式直写磁盘，避免百兆原图驻留内存；干净关闭后重启走 SQLite `immutable=1` 只读零拷贝预检。
- **故障隔离与可恢复**：数据库升级与快照演练先在私有副本验证；异常退出自动保留现场；设置页内置数据库快照创建、核验与独立窗口恢复副本确认流程。

---

## 快速开始

当前通过 GitHub Release 提供 **Linux x86_64 AppImage**（重点测试环境为 CachyOS／KDE）与 **Windows x86_64 单文件免安装便携 EXE**（均内置启用 Cookie 加密的 Electron 43.8.6 运行时，无需宿主安装 Node 或 Electron）。

### Linux x86_64（AppImage）

1. 前往 [v1.0.18 发布页](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.18) 下载 `animewallpapers-1.0.18-x86_64.AppImage` 与 `SHA256SUMS` 至同一目录（仓库与 Release 当前为私有，需对应访问权限）。
2. 校验完整性并启动：

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.18-x86_64.AppImage
./animewallpapers-1.0.18-x86_64.AppImage
```

### Windows x86_64（单文件便携 EXE）

1. 前往 [v1.0.18 发布页](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.18) 下载 `animewallpapers-1.0.18-win32-x64-portable.exe` 与 `SHA256SUMS-windows`。
2. 校验 SHA-256 后直接双击运行（免安装、不写注册表，首次校验释放运行时约 1–2 秒，二次启动秒开；未签名私有版本遇 SmartScreen 点击「更多信息 → 仍要运行」）。

> [!TIP]
> - Linux 未启用 FUSE 时，追加 `--appimage-extract-and-run` 即可免挂载运行。
> - 使用「记住登录」与 Konachan 加密持久会话：Linux 需 Secret Service（如 `ksecretd`／`gnome-keyring`）与 `/usr/bin/secret-tool`；Windows 使用系统 Credential Manager 与 DPAPI/App-Bound 加密，不可用时自动降级为内存会话。

> [!IMPORTANT]
> - **内容分级提示**：首次启动默认内容分级为 **`All`**，源站包含成人内容；可在顶部栏随时切换为 `Safe` 等级别，选择将持久保存并立即生效。
> - **v1.0.18 升级与回退提示**：双平台共用 SQLite **schema 23**（Linux 沿用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，与 1.0.15–1.0.17 完全兼容可直接回退；Windows 数据存于 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\`，替换新版便携 EXE 即无缝延续）。从 Linux 1.0.6–1.0.14（schema 22）升级会自动迁移，回退请使用升级前备份恢复（详见 [升级与恢复指南](docs/UPGRADE_RECOVERY.md)）。
> - **当前范围边界**：暂不提供 macOS 版本，亦不包含自动设置桌面壁纸功能；Windows 实机 GUI 验收随 v1.0.18 发布跟进。

---

## 源码开发与文档

<details>
<summary><strong>展开查看本地开发、检查与打包常用命令</strong></summary>

依赖工具链与隔离环境准备详见 [开发指南](docs/DEVELOPMENT.md) 与 [开发基准](docs/DEVELOPMENT_BASELINE.md)。

```bash
# 前端类型检查与 18 组离线回归
npm run check
npm run check:offline

# Rust 格式、严格静态检查与全量离线测试
npm run rust -- fmt --check --manifest-path backend/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path backend/Cargo.toml --all-targets --all-features -- -D warnings
npm run rust -- test --locked --offline --manifest-path backend/Cargo.toml

# 源码调试构建与本机独立目录试跑（启用加密运行时）
npm run build:desktop:debug
bash scripts/run-electron-trial.sh --debug --encrypted-runtime

# 构建正式 Release 并封装 AppImage
npm run build:desktop
python3 scripts/package_appimage.py
```

</details>

| 文档 | 内容说明 |
| --- | --- |
| [使用指南](docs/TRIAL.md) | AppImage 与源码入口启动、日常使用与回退步骤 |
| [发行说明 (1.0.18)](docs/releases/appimage-1.0.18.md) | 本版完整变更、双平台启动、运行依赖与升级注意事项 |
| [更新记录](CHANGELOG.md) | 从 1.0.0 至 1.0.18 的版本演进历史 |
| [当前状态](STATUS.md) | 现行交付基线、程序身份与已确认的验证边界 |
| [架构说明](docs/ARCHITECTURE.md) | 模块职责、安全边界与调用链说明 |
| [升级与恢复](docs/UPGRADE_RECOVERY.md) | Schema 迁移兼容、数据备份与快照恢复流程 |
| [隐私说明](docs/PRIVACY.md) | 本地存储分区、密钥环与会话凭据隔离策略 |
| [开发指南](docs/DEVELOPMENT.md) | 环境隔离、检查命令与贡献流程 |

---

## 许可与声明

- **自有源码**：保留所有权利，当前暂未授予公开复制、修改或再分发许可，详见 [应用许可](docs/APPLICATION_LICENSE.md)。
- **第三方组件**：依赖声明与原文归档见 [第三方声明](docs/THIRD_PARTY_NOTICES.md) 与 [依赖许可清单](docs/DEPENDENCY_LICENSES.md)。
- **图片内容**：所有浏览与保存的作品版权归各自画师与权利人所有，请遵守源站服务条款及作品原始授权。
