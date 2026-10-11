# Git 开发进度记录

## 2026-10-10：上传 M0／M1 原型进度

- 仓库：[ChasYuan/animewallpaper](https://github.com/ChasYuan/animewallpaper)（私有）。
- 开发分支：[codex/prototype-progress](https://github.com/ChasYuan/animewallpaper/tree/codex/prototype-progress)。
- 提交：[60dbaa013b5b01c9547eba5ff5e28f21d2b6eb18](https://github.com/ChasYuan/animewallpaper/commit/60dbaa013b5b01c9547eba5ff5e28f21d2b6eb18)，`feat: add M0/M1 wallpaper prototype foundations`。
- 该提交接续远端已有规划／参考资料历史；`main` 保持原提交，未合并 PR 或发布发行版。
- 上传内容：70 个文件，包含 Tauri／Svelte 原型、API／已验证网页读取、受控预览、虚拟网格、SQLite 迁移与设置、结构化查询、账号模拟、锁文件、CI 和验证文档。工具链、缓存、运行数据、构建产物与凭据未纳入提交。

上传前已有验证：42 项 Rust 离线测试、3 项网格测试、类型检查、格式检查、严格 Clippy 和 Linux 原生 Release 构建通过；KDE WebView 验证边界见 [查询契约记录](validation/query-contract-2026-10-10.md)及相关验证文档。

上传核验：远端提交的文件树 SHA 与本地暂存树均为 `2e6f80119e4efa214b2098421d234513647f3cae`；本地分支和 `origin/codex/prototype-progress` 指向同一提交。同步完成时工作区干净，`git diff --check` 通过，`git fsck --full` 未报告缺失或损坏对象（存在未引用的 tree 对象，未清理）。

上传通过 GitHub 连接器完成。命令行 HTTPS Git 当时未配置可用凭据；连接器授权不等于命令行已登录，后续命令行 fetch／push 仍需可用的 Git 身份验证。

[GitHub Actions 首次运行](https://github.com/ChasYuan/animewallpaper/actions/runs/38061688242)由此次上传触发。记录时 API 返回 `in_progress`、`conclusion: null`，Linux／macOS CI 结果尚未确认。此状态是记录时的快照，后续应核对实际结果；CI 构建也不能替代 Flatpak、GNOME、Mac 实机、双站账号和性能验收。

后续开发起点及未完成项继续以 [TODO](../TODO.md) 为准。本文记录上传事实，不改变里程碑的验收状态；本记录本身属于上传之后新增的文档。
