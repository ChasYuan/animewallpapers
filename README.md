<div align="center">

<img src="backend/icons/128x128@2x.png" alt="animewallpapers 图标" width="88" height="88" />

# animewallpapers

**面向 Linux 与 Windows 桌面的 Yande.re &amp; Konachan 双站动漫壁纸图库**

雾蓝／墨蓝新拟物桌面体验 · Svelte 5 + Electron 43 + Rust 业务核心 · 从标签发现、高清细看到本地图库与流式原图下载

<p>
  <a href="https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.18"><img alt="Release v1.0.18" src="https://img.shields.io/badge/release-v1.0.18-305e91?style=flat-square" /></a>
  <img alt="Platform Linux AppImage & Windows Portable EXE" src="https://img.shields.io/badge/platform-Linux%20AppImage%20%7C%20Windows%20Portable%20EXE-44688c?style=flat-square" />
  <img alt="Stack Electron 43 · Svelte 5 · Rust · SQLite" src="https://img.shields.io/badge/stack-Electron%2043%20%C2%B7%20Svelte%205%20%C2%B7%20Rust%20%C2%B7%20SQLite-2c4d6e?style=flat-square" />
  <img alt="Dual-Site Yande.re & Konachan" src="https://img.shields.io/badge/sites-Yande.re%20%26%20Konachan-2e7854?style=flat-square" />
</p>

<p>
  <a href="https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.18"><strong>下载 v1.0.18</strong></a>
  &nbsp;·&nbsp;
  <a href="#界面一览">界面一览</a>
  &nbsp;·&nbsp;
  <a href="#核心能力">核心能力</a>
  &nbsp;·&nbsp;
  <a href="#架构与安全设计">架构设计</a>
  &nbsp;·&nbsp;
  <a href="#快捷键速查">快捷键</a>
  &nbsp;·&nbsp;
  <a href="#快速开始">快速开始</a>
  &nbsp;·&nbsp;
  <a href="CHANGELOG.md">更新记录</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/gui-main-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/gui-main-light.webp" />
  <img alt="animewallpapers 主浏览界面" src="docs/images/gui-main-light.webp" width="100%" />
</picture>

<sub>界面随 GitHub 深浅主题自动切换（浅色雾蓝 / 深色墨蓝） · 基于项目真实 Svelte 5 界面渲染，画面插画为原创演示素材</sub>

</div>

---

## 项目简介

**animewallpapers** 是一款面向 **Linux（重点适配 CachyOS／KDE 与 4K 高刷大屏）** 与 **Windows x86_64** 桌面的双站动漫壁纸浏览与收藏客户端。它将 **Yande.re** 与 **Konachan** 收进同一个轻快、克制的原生感桌面应用，采用统一的左上光源新拟物视觉语言（浅色雾蓝／深色墨蓝），并由独立隔离的 **Rust 业务核心 + SQLite（schema 23）** 负责全部数据契约、磁盘缓存、分块流式下载与凭据隔离。

双平台共用同一套界面与 Rust 业务核心，零重复业务逻辑。相比在浏览器中多标签跳转、频繁处理站点验证或散落保存文件，animewallpapers 让你在一个地方流畅完成 **检索 → 筛选 → 高清细看 → 本地收藏／源站评分 → 原图落盘** 的完整日常动线。

---

## 界面一览

### 1. 浅色雾蓝 × 深色墨蓝双主题主图库

48px 一体化标题栏整合前进／后退／刷新、单行搜索框、查询收藏星标及下载／账号／设置／帮助入口；下方提供双站胶囊切换、热门／最新／随机、我的标签、我的图库、内容分级与多维筛选。虚拟滚动网格支持三档密度，在图卡底部单行对齐展示分辨率、总分与中文分级徽标，滚动流畅且离屏资源自动释放。

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/gui-main-light.webp" alt="浅色雾蓝主图库界面" width="100%" />
      <sub><strong>浅色雾蓝（Light）</strong> · 柔和纸感底板与局部磨砂浮层</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/gui-main-dark.webp" alt="深色墨蓝主图库界面" width="100%" />
      <sub><strong>深色墨蓝（Dark）</strong> · 低眩光深灰蓝底板，夜间看图更专注</sub>
    </td>
  </tr>
</table>

### 2. 沉浸式 75:25 高清详情看图

固定 75:25 主辅比例不随图片或标签内容抖动：顶部控制栏集成清晰度切换（高清预览／JPEG／原图）与缩放控制；右侧集中呈现尺寸、总分、分级、投稿者、本地收藏、**源站 0–3 星个人评分**与**常显四版本下载行**；底部固定标签区按画师、角色、作品、社团、风格与一般类别着色并配图标，点击即可转入对应标签检索。

<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/gui-viewer-dark.webp" />
    <source media="(prefers-color-scheme: light)" srcset="docs/images/gui-viewer-light.webp" />
    <img alt="animewallpapers 75:25 详情看图界面" src="docs/images/gui-viewer-light.webp" width="100%" />
  </picture>
  <sub>支持滚轮与拖拽零延迟跟手、左键双击 <code>100% ↔ 200%</code> 平滑缩放（动态上限最高 16× 1:1 像素）、切换清晰度保留缩放位置及后续 3 张预取</sub>
</div>

### 3. 核心工作流界面

<table>
  <tr>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/gui-konachan-popular-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/images/gui-konachan-popular-light.webp" />
        <img alt="Konachan 热门周期排行界面" src="docs/images/gui-konachan-popular-light.webp" width="100%" />
      </picture>
      <h4>双站热门周期排行</h4>
      <p>随时切换 Yande.re 与 Konachan，两站请求与会话完全隔离。支持按 <strong>日／周／月／年</strong> 等宽日期条快速翻阅热门排行，公开列表 5 分钟内切回即刻复用。</p>
    </td>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/gui-filters-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/images/gui-filters-light.webp" />
        <img alt="多维组合筛选与搜索语法双向同步界面" src="docs/images/gui-filters-light.webp" width="100%" />
      </picture>
      <h4>多维筛选与搜索语法双向同步</h4>
      <p>支持排序、宽高范围、画面比例（横图／竖图／方图）、总评分与日期区间组合筛选；应用后自动规范回显至顶部单行搜索框，亦可手输元语法反向联动面板。</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/gui-downloads-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/images/gui-downloads-light.webp" />
        <img alt="流式下载记录与完整性核验界面" src="docs/images/gui-downloads-light.webp" width="100%" />
      </picture>
      <h4>分块流式下载与完整性核验</h4>
      <p>自定义并记住保存目录；大于 4 MiB 的原图（最高 100 MiB）采用 <strong>64 KiB 分块流式直写 <code>.part</code></strong> 与单遍校验，原子提交绝不覆盖同名文件，支持取消、核验重试与重启复验。</p>
    </td>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/gui-settings-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/images/gui-settings-light.webp" />
        <img alt="双栏外观主题、磁盘缓存与数据库快照设置界面" src="docs/images/gui-settings-light.webp" width="100%" />
      </picture>
      <h4>外观材质、磁盘缓存与快照备份</h4>
      <p>双栏设置集中管理主题、三档网格密度、局部磨砂开关、<strong>1–100 GiB 共用磁盘缓存</strong>、双站账号登录与<strong>数据库快照／独立恢复副本</strong>，清晰呈现本地保留策略。</p>
    </td>
  </tr>
</table>

---

## 核心能力

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>双站纯 API 检索与发现</h3>
      <ul>
        <li>Yande.re 经 Rust HTTP API 直连，Konachan 经同 Session 隔离世界受限流式 API（含 20 MiB 专用 JPEG），零业务 HTML／DOM 解析回退。</li>
        <li>支持标签实时补全、排除标签、投稿者筛选、热门（日／周／月／年）、最新与随机换批，以及全局内容分级即时生效与持久化。</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>高刷虚拟网格与丝滑看图</h3>
      <ul>
        <li>针对 4K／160 Hz 等高刷新率大屏调优滚轮动画与拖拽合批，预览队列有界调度，离屏图像及时回收。</li>
        <li>主图库、本地收藏与浏览历史均支持页内连续切图；详情返回自动定位并恢复当前浏览条目的键盘焦点。</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>独立本地图库与我的标签</h3>
      <ul>
        <li>内置 <strong>本地收藏</strong>（支持结构化 JSON 导出与审阅后无损合并导入）、<strong>我的标签</strong>（单标签跨站复用＋组合筛选书签，可设默认主页）、<strong>搜索历史</strong> 与 <strong>查看历史</strong>。</li>
        <li>本地收藏与源站账号完全独立，退出登录或取消源站收藏不会误删本地收藏或已保存图片。</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>双站独立账号与加密持久会话</h3>
      <ul>
        <li>勾选「记住登录」后凭据仅交系统安全存储（Linux Secret Service／Windows Credential Manager），不落明文配置、业务库或日志。</li>
        <li>Konachan 通过系统真密钥环加密门控时保留受控持久 Session，重开经隐藏窗口静默预热免重复验证（弱后端自动退回内存）；详情支持 0–3 星源站评分直写与权威回读核对。</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>可靠流式下载与数据可恢复</h3>
      <ul>
        <li>预览／Sample／JPEG／原图全版本常显精确尺寸与体积，下载前预检目录许可与目标文件，绝不覆盖已有同名文件。</li>
        <li>支持异常退出状态保留、重启流式 SHA-256 复验、数据库快照核验、隔离演练以及独立窗口恢复副本审阅切换。</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>克制的新拟物视觉与无障碍</h3>
      <ul>
        <li>统一左上光源浅色雾蓝／深色墨蓝语义变量、物理按键阻尼微动效、等宽数字与细圆角滚动条。</li>
        <li>适配高 DPI 与窄窗口双行自适应标题栏，完整遵循系统 <code>prefers-reduced-motion</code>、<code>prefers-reduced-transparency</code>、<code>forced-colors</code> 与 IME 组合输入保护。</li>
      </ul>
    </td>
  </tr>
</table>

---

## 架构与安全设计

界面呈现、受限会话传输与核心业务彻底解耦：Electron 仅作为安全外壳与 Konachan 受限会话载体（关闭远端 Node、启用沙箱与上下文隔离、校验 IPC 发送者与固定 HTTPS 路由）；所有业务契约、缓存、流式下载、凭据隔离与 SQLite 短事务均收敛在独立 **Rust `desktop-worker`** 进程中。

```mermaid
flowchart LR
    UI["Svelte 5 + TypeScript<br/>新拟物界面 / 虚拟网格 / 75:25 看图"]
    Host["Electron 43.8.6 主进程<br/>安全 IPC / preview:// 流 / 跨平台标题栏"]
    KSession["Konachan 隔离会话<br/>同 Session 隔离世界流式 API & JPEG"]
    Worker["Rust 业务核心 desktop-worker<br/>查询契约 / 调度 / 流式下载 / 同步队列"]
    Platform["OS 适配层<br/>SQLite Schema 23 / 磁盘缓存 / 系统密钥环"]

    UI <-->|"有界 JSON IPC · preview:// 二进制流"| Host
    Host <-->|"定长二进制帧私有管道"| Worker
    Worker <-->|"受限反向流"| KSession
    Worker <-->|"Yande.re Rust API / .part 落盘 / 短事务"| Platform
```

### Linux 与 Windows 跨平台共享与适配边界

业务与界面 100% 复用，平台差异严格收敛于 `backend/src/platform/` 与 `desktop/platform.cjs`：

| 维度 | Linux x86_64 | Windows x86_64 |
| --- | --- | --- |
| 分发形式 | `AppImage`（内置加密 Electron 43.8.6） | 单文件免安装便携 `EXE`（原生 Rust GUI 引导壳＋首次校验释放缓存，二次秒开） |
| 凭据安全存储 | Secret Service（`ksecretd`／`gnome-keyring`＋`secret-tool`） | Windows Credential Manager（`CredReadW`／`CredWriteW`） |
| Konachan 持久加密门控 | `os_crypt_async` 核验 `v11` 真密钥环（弱后端自动退回内存） | `os_crypt_async` 核验 DPAPI `v10`／App-Bound `v20` 加密回环 |
| 无覆盖发布与文件打开 | `linkat`／`O_NOFOLLOW`、`xdg-open` | `MoveFileExW`、非法文件名确定性清洗、`ShellExecuteW` |
| 业务数据目录（Schema 23） | `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/` | `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\` |

- **性能与低内存**：预览与高清共享有界网络槽与 1–100 GiB 磁盘 LRU 缓存；>4 MiB 原图流式直写不驻留内存；干净关闭后重启走 SQLite `immutable=1` 只读零拷贝预检。
- **隐私与恢复**：凭据仅用于目标站点认证 API 并内存清零，绝不导出浏览器 Cookie；快照不包含凭据，支持先在独立恢复副本窗口核验再决定下次启动切换。

---

## 快捷键速查

| 场景 | 快捷键 | 作用 |
| --- | --- | --- |
| 主界面 | <kbd>/</kbd> 或 <kbd>Ctrl</kbd> + <kbd>K</kbd> | 聚焦并全选顶部搜索框 |
| 主界面 | <kbd>Alt</kbd> + <kbd>←</kbd> / <kbd>Alt</kbd> + <kbd>→</kbd> | 浏览历史后退 / 前进 |
| 主界面 | <kbd>↑</kbd> <kbd>↓</kbd> <kbd>←</kbd> <kbd>→</kbd> / <kbd>Home</kbd> / <kbd>End</kbd> | 网格键盘导航，<kbd>Enter</kbd> 打开详情 |
| 详情看图 | <kbd>←</kbd> / <kbd>→</kbd> 或 <kbd>A</kbd> / <kbd>D</kbd> | 上一张 / 下一张（支持主图库、本地收藏、浏览历史与跨页续翻） |
| 详情看图 | <kbd>+</kbd> / <kbd>-</kbd> / <kbd>0</kbd> / 左键双击 | 放大 / 缩小 / 适应窗口 / `100% ↔ 200%` 平滑切换 |
| 详情看图 | <kbd>Shift</kbd> + 方向键 / 鼠标拖拽 | 平移已放大的画面 |
| 详情看图 | <kbd>F</kbd> | 加入或移除本地收藏 |
| 详情看图 | <kbd>S</kbd> 或 <kbd>↓</kbd> | 源站 3 星评分快捷同步（同时加入源站收藏） |
| 详情看图 | <kbd>Esc</kbd> | 关闭详情并将焦点精准归位至当前浏览条目 |

---

## 快速开始

当前通过 GitHub Release 提供 **Linux x86_64 AppImage** 与 **Windows x86_64 单文件免安装便携 EXE**（均内置锁定并启用 Cookie 加密的 Electron 43.8.6 运行时，无需宿主安装 Node 或 Electron）。

### Linux x86_64（AppImage）

1. 前往 [v1.0.18 发布页](https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.18) 下载 `animewallpapers-1.0.18-x86_64.AppImage` 与 `SHA256SUMS` 至同一目录。
2. 校验摘要并启动：

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.18-x86_64.AppImage
./animewallpapers-1.0.18-x86_64.AppImage
```

### Windows x86_64（单文件免安装便携 EXE）

1. 前往 [v1.0.18 发布页](https://github.com/ChasYuan/animewallpapers/releases/tag/v1.0.18) 下载 `animewallpapers-1.0.18-win32-x64-portable.exe` 与 `SHA256SUMS-windows`。
2. 校验 SHA-256 一致后直接双击运行（免安装、零注册表写入；首次释放运行时约 1–2 秒，二次启动秒开）：

```powershell
Get-FileHash .\animewallpapers-1.0.18-win32-x64-portable.exe -Algorithm SHA256
```

> [!TIP]
> - **Linux 无 FUSE 环境**：追加 `--appimage-extract-and-run` 即可免挂载运行。
> - **Windows SmartScreen**：个人构建未购买商业代码签名，首次运行若弹出提示，点击「更多信息 → 仍要运行」即可。
> - **记住登录与加密持久会话**：Linux 需 Secret Service（如 `ksecretd`／`gnome-keyring`）与 `/usr/bin/secret-tool`；Windows 使用系统 Credential Manager 与 DPAPI／App-Bound 加密；不可用时自动退回内存会话，不降级明文。
> - **可选启动开关**：环境变量设置 `ANIMEWALLPAPER_K_API_WRITE=0` 以只读模式启动（禁用 Konachan 写回）；设置 `ANIMEWALLPAPER_SYSTEM_TITLEBAR=1` 临时回退原生系统标题栏。

> [!IMPORTANT]
> - **内容分级提示**：首次启动默认内容分级为 **`All`**，源站包含成人内容；可在发现栏随时切换为 `Safe` 等分级，选择持久保存并即时生效。
> - **Schema 23 兼容与升级**：双平台共用 SQLite **schema 23**。Linux 1.0.15–1.0.18 同属 schema 23，正常退出即可直接回退；Windows 替换新版便携 EXE 即可无感延续原数据；从 Linux 1.0.6–1.0.14（schema 22）升级会自动迁移，回退请使用升级前备份（详见 [升级与恢复指南](docs/UPGRADE_RECOVERY.md)）。
> - **当前范围边界**：暂不提供 macOS 版本，亦不包含自动设置桌面壁纸功能；Windows 便携 EXE 已通过双平台 CI 自动化全链路验证，真实 Windows 桌面 GUI 验收随 v1.0.18 发布后实机试用确认。

---

## 源码开发与文档

<details>
<summary><strong>展开查看本地开发、离线检查与打包常用命令</strong></summary>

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

# 构建正式 Release 并封装 Linux AppImage
npm run build:desktop
python3 scripts/package_appimage.py
```

</details>

| 文档 | 内容说明 |
| --- | --- |
| [使用指南](docs/TRIAL.md) | Linux AppImage、Windows 便携 EXE 与源码入口启动、日常操作与回退步骤 |
| [发行说明 (1.0.18)](docs/releases/appimage-1.0.18.md) | 本版跨平台改动、双平台校验启动、运行依赖与兼容说明 |
| [更新记录](CHANGELOG.md) | 从 1.0.0 至 1.0.18 的完整版本演进历史 |
| [当前状态](STATUS.md) | 现行正式交付基线、程序身份与已确认的验证边界 |
| [架构说明](docs/ARCHITECTURE.md) | 模块职责、跨平台适配边界、安全模型与调用链说明 |
| [界面对齐规范](docs/UI_ALIGNMENT.md) | 雾蓝／墨蓝新拟物视觉材质、页面骨架与交互焦点不变式 |
| [升级与恢复](docs/UPGRADE_RECOVERY.md) | Schema 迁移兼容、完整数据备份与快照恢复副本流程 |
| [隐私说明](docs/PRIVACY.md) | 本地存储分区、系统密钥环与会话凭据隔离策略 |
| [开发指南](docs/DEVELOPMENT.md) | 环境隔离、按改动运行检查命令与文档归属约定 |

---

## 贡献者

<table>
  <tr>
    <td align="center" width="180">
      <a href="https://github.com/ChasYuan">
        <img src="https://avatars.githubusercontent.com/u/11503296?v=4&s=128" width="64" height="64" alt="ChasYuan" /><br />
        <sub><strong>ChasYuan</strong></sub>
      </a><br />
      <sub>项目作者与维护者</sub>
    </td>
    <td align="center" width="180">
      <a href="https://github.com/gemini-code-assist">
        <img src="https://avatars.githubusercontent.com/u/200291788?v=4&s=128" width="64" height="64" alt="Gemini" /><br />
        <sub><strong>Gemini</strong></sub>
      </a><br />
      <sub>AI Agent Contributor</sub>
    </td>
  </tr>
</table>

---

## 许可与声明

- **自有源码**：仓库公开可见，保留所有权利（All Rights Reserved），未授予复制、修改或再分发许可，详见 [应用许可](docs/APPLICATION_LICENSE.md)。
- **第三方组件**：依赖声明与许可原文归档见 [第三方声明](docs/THIRD_PARTY_NOTICES.md) 与 [依赖许可清单](docs/DEPENDENCY_LICENSES.md)。
- **图片内容**：所有浏览与保存的作品版权均归各自画师与权利人所有，请遵守源站服务条款及作品原始授权；本介绍页面中展示的界面示例插画为原创演示素材。
