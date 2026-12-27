# 本机升级、备份与恢复

更新：2026-12-27。

## 数据格式与每版升级验收

同一发行渠道沿用原数据目录。业务库和缓存索引各自维护版本：新增 SQLite 迁移须追加到现有序列并在事务中提交；设置新增字段为旧数据提供默认值；收藏搜索、历史与备份等持久化 JSON 改动结构时须兼容旧格式并实测复验。窗口配置保留同格式新增字段，遇更高格式版本则保留原文件并使用默认尺寸；账号恢复与撤权记录遇未知格式停止自动恢复；缓存索引独占打开后按版本原地迁移，遇更高格式保留原件并停用磁盘缓存。

每次交付前，用上一发行版 worker 在临时目录生成数据，再用当前 worker 验证首次打开、迁移、设置重启与旧备份可读；改动数据格式时再覆盖最早受影响的发行版。跨版本复验命令：

```bash
DESKTOP_PREVIOUS_WORKER_BINARY=/path/to/previous/desktop-worker \
DESKTOP_WORKER_BINARY=/path/to/current/desktop-worker \
node --test-isolation=none --test --test-name-pattern='正式旧版数据升级' scripts/desktop-worker.test.cjs
```

当前业务库启动预检允许单文件 512 MiB、含旁文件合计 1 GiB（干净关闭且无待迁移时直接执行 `immutable=1` 核心表结构只读零拷贝预检），数据库快照上限为 512 MiB（最多 8 份）；扩大存储规模前须同步调整并验证快照与恢复边界。

## 当前数据目录与版本兼容

- **随包 AppImage / Windows 便携 EXE 数据目录**：
  - Linux：`${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`（`data/` 为业务库与缓存，`profile/` 与 `recovery-ui/` 由 Electron 使用，其中 `profile/webpage-profiles/konachan/` 在加密门控通过时保存加密会话）。
  - Windows：`%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.electron-trial\`（与单文件便携运行时释放缓存 `%LOCALAPPDATA%\io.github.ChasYuan.animewallpaper.portable-runtime\` 物理分离，升级替换便携 EXE 时原数据自动延续）。
- **源码试用数据目录**：仓库内 `.tools/electron-d1/`，与随包版完全隔离，不自动互相导入，也不自动转换或删除旧钱包凭据。
- **Schema 兼容与回退**：
  - **1.0.15／1.0.16／1.0.17／1.0.18** 共用 SQLite **schema 23**（在 schema 22 基础上新增 `downloads_destination` 与 `sync_operations_state_site` 查询索引）；同平台相邻版本间回退正常退出后启动保留的上一版包即可。从 **1.0.6–1.0.14（schema 22）** 升级会自动迁移至 schema 23；旧 worker 拒绝读取更高版本 schema，回退至 1.0.14 及更早版本须正常退出新版、另存当前数据后恢复升级前的完整备份。
  - **1.0.6–1.0.14** 共用 SQLite **schema 22**。同 schema 相邻版本回退时正常退出新版并启动保留的上一版 AppImage 即可。
  - **1.0.4／1.0.5** 使用 **schema 21**，升级后同样需通过升级前完整备份回退。

启动命令与校验见[使用指南](TRIAL.md)，程序身份见[当前状态](../STATUS.md)。

## 快照与恢复副本

使用设置中的快照／恢复入口前先正常关闭其他版本和恢复窗口，保留原业务目录及外部下载。业务快照不包含浏览器 profile、系统钱包凭据或全部外部下载（附加图片备份最多 1000 条／128 MiB）。恢复副本在独立窗口核对后，再明确确认下次启动选择，不在线替换活动库；恢复副本会撤销登录与外部目录许可，未知写回须先只读核验，不自动重放。
