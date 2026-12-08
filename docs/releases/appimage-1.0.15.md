# animewallpapers 1.0.15 · Linux x86_64 AppImage

本版解决 Konachan 每次重启反复验证与登录恢复体验，并在保持原有新拟物视觉风格的前提下完成界面动效精雕、全栈性能与高可用加固以及 4 项底层架构深改。

## 主要变化

- **Konachan 持久加密会话与免重复验证**：通过异步 `os_crypt_async` 密文探针核验真系统密钥环（`v11` 前缀，弱后端 `v10`/不可用自动退回内存模式），在受控 `0700` 私有目录持久化加密访问验证 Cookie 并于退出时刷盘；重开应用后在后台隐藏窗口静默预热直通，仅在访问挑战失效时才弹窗；系统钱包可用时默认勾选记住登录，切入 Konachan 或打开账号面板按需静默恢复。
- **新拟物界面与动效精雕**：延续原有雾蓝／墨蓝左上光源材质，补充按键物理阻尼过渡、主按钮专属着色光影、详情凹槽下载行与进度条、细圆角滚动条与等宽数字，优化缩略图解码柔和定格、详情按钮／双击 180ms 平滑缩放与拖拽／滚轮零延迟跟手；完整遵循 `prefers-reduced-motion`、`prefers-reduced-transparency`、`data-glass="off"` 与 `forced-colors`。
- **全栈性能、鲁棒性与高可用加固**：修复大于 16 MiB 原图触发预览磁盘缓存 `CHECK` 约束打死缓存的问题；为取消／关闭／优先级类命令设立独立控制槽并补齐 worker 异常回执；收拢全部 IPC 响应与事件至单一 `stdout-writer` 写线程（取消事件优先队列，消除双向管道死锁）；大图／原图（>4 MiB，最高 100 MiB）改为 64 KiB 分块流式直写 `.part` 与单遍 MD5+SHA-256 校验；优化虚拟网格、高清预取、预览队列及 Electron 宿主内存与句柄回收。
- **启动预检、下载恢复与 Schema 23 索引**：放宽启动预检上限至 512 MiB／1 GiB 并为干净关闭库提供 `immutable=1` 只读零拷贝预检；已提交下载重启改为 64 KiB 流式 SHA-256 复验、后台恢复让路用户手动核验并在退出时即时中止，解除未记住外置目录 1000 条容量死锁；业务库升级至 **SQLite schema 23**（新增 `downloads(destination)` 与 `sync_operations(state, site)` 索引，并下推 `view_history` 分页查询）。

## 启动与升级

将 AppImage 与 `SHA256SUMS` 下载到同一目录。升级前正常退出旧版，**强烈建议先在设置中创建数据库快照或备份完整数据目录及外部下载文件**。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.15-x86_64.AppImage
./animewallpapers-1.0.15-x86_64.AppImage
```

无 FUSE 时可追加 `--appimage-extract-and-run`。包内提供启用 Cookie 加密的 Electron 43.8.6。系统库见附件 `native-requirements.txt`，记住登录与 Konachan 加密持久会话需要 Secret Service（如 `ksecretd`/`gnome-keyring`）和 `/usr/bin/secret-tool`。

**Schema 23 升级与回退提示**：1.0.15 沿用数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，首次打开时自动将业务库由 SQLite **schema 22** 升级至 **schema 23**。旧版 1.0.6–1.0.14 无法直接打开 schema 23 数据库；如需回退，请正常退出 1.0.15、另存当前数据后恢复升级前备份。详细步骤见附件 `UPGRADE_RECOVERY.md`，包体及 worker 身份见 `manifest.json`。
