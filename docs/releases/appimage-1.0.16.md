# animewallpapers 1.0.16 · Linux x86_64 AppImage

本版基于全仓代码、架构与设计审查完成系统性缺陷修复、登录与单图评分请求降噪、凭据与同步队列闭环加固，并清理零调用旧接口与冗余模块（净精简约 5,300 行代码）。

## 主要变化

- **双站登录与单图评分大幅降噪**：
  - 取消 Yande.re 登录强制 3 星收藏样本锚点，登录仅需单次 `/user/check.json`，完整支持 **0 收藏账号**。
  - 单图个人评分观测大幅减少请求放大：Yande.re 降至 **1–2 次** HTTP（有评分 1 次、未评分确认 2 次；写回全流程由 23 次降至 4 次）；Konachan 移除冗余公开 `/user.json` 复核并降至 **4 次**互斥分桶查询（写回确认由 11 次降至 5 次）。
- **核心缺陷修复与高可用加固**：
  - 修复随机浏览契约（统一为 `Discovery::Latest + Sort::Random`）、分页追加与新搜索的请求代次竞争、Konachan JPEG 取消与分片偏移串行、关闭排空与 WAL 收尾、`verify_file` 校验竞态、下载 500+500 容量死锁、快照 512 MiB／1 GiB 预算对齐与 `prepare_generation` 守卫。
  - 加固凭据与平台隔离：`connect_account_read` 直接反序列化至清零缓冲不经中间 JSON 树；清理失败／身份不符遗留钱包条目并同步登录代次；`secret-tool` 退出后管道排空限 500ms 防止守护进程继承 FD 挂起；Electron AppImage 下清理 `APPDIR`/`APPIMAGE`/`LD_LIBRARY_PATH`；带图快照恢复同步重绑未完成下载目标路径；双站元数据校验与大小写规范用户名对齐。
  - 同步队列在触及单账号 1,000／全局 10,000 硬上限时自动淘汰最旧终态记录（`confirmed`/`conflict`/`failed`，保留最近 200 条终态记录），绝不触碰活动/未决记录或其他账号数据，配合详情内联同步按钮形成冲突自愈闭环。
- **前端交互修复与精简去冗余**：
  - 修复详情顶层弹窗检测、下载提交即时反馈、关闭收藏查看器取消在途查询、显示设置保存脏标记、未提交搜索草稿干扰筛选、登录报错保留用户名与表单、本地收藏忙碌防误触、虚拟网格焦点/缩放重置及 `KonachanAccess` 紧凑模式重复回调。
  - 下线未接入或已替代的 `AccountVote`／`SyncHistory`、`account-write` 特性、7 条零调用远程收藏镜像扫描命令、2 条死下载偏好命令及 63 条零引用文案，并将 `browser-role.cjs` 迁入 `desktop/`，保留全部 SQLite 迁移历史。

## 启动与升级

将 AppImage 与 `SHA256SUMS` 下载到同一目录。升级前正常退出旧版，建议先在设置中创建数据库快照或备份完整数据目录及外部下载文件。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.16-x86_64.AppImage
./animewallpapers-1.0.16-x86_64.AppImage
```

无 FUSE 时可追加 `--appimage-extract-and-run`。包内提供启用 Cookie 加密的 Electron 43.8.6。系统库见附件 `native-requirements.txt`，记住登录与 Konachan 加密持久会话需要 Secret Service（如 `ksecretd`/`gnome-keyring`）和 `/usr/bin/secret-tool`。

**Schema 23 兼容与回退提示**：1.0.16 沿用数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/` 与 **SQLite schema 23**（与 **1.0.15** 完全兼容，可在 1.0.15 与 1.0.16 之间直接正常退出回退）。从 **1.0.6–1.0.14（schema 22）** 升级会自动迁移至 schema 23；如需回退至 1.0.14 及更早版本，请恢复升级前备份。详细步骤见附件 `UPGRADE_RECOVERY.md`，包体及 worker 身份见 `manifest.json`。
