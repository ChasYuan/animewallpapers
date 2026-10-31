# 当前状态

更新：2026-10-31。当前正式交付为 **1.0.2 Linux x86_64 本机个人 AppImage**。源码与发行记录同步私有仓库，没有创建公开 Release；旧版身份和证据保留。启动与系统要求见 [README](README.md)，变化与边界见 [发行说明](docs/releases/appimage-1.0.2.md)。

## 发行身份

- 文件：`releases/1.0.2/animewallpapers-1.0.2-x86_64.AppImage`，85,871,096 字节。
- SHA-256：`7e581cccc9de118596c4801978ae57d943e9f031d58c55e6c17799d62ed17ec5`。
- 普通 Release，无 smoke 或受控写回特性；Ubuntu 22.04 构建基线，GLIBC 2.35／GLIBCXX 3.4.30，GTK 3.24.52 关闭 Tracker。
- 同目录提供校验、许可证、审计、清单和匹配第三方源码附件；二进制不纳入 Git。身份登记见 [manifest](docs/releases/manifest.json)，完整验证见 [证据](docs/validation/appimage-1.0.2-2026-10-31.json)。

## 1.0.2 行为

- 系统 Secret Service 记住登录，重启重新认证并核对稳定账号身份；钱包不可用时仅保留内存会话。
- 会话内返回／前进恢复查询、分级、有界列表、随机批次、滚动及详情；投稿者可打开公开资料与投稿网格。
- 详情默认高清、下载常驻展开；标签块显示名称及类别，多时自动换行。已校验高清正文在内存有界复用，重启或清缓存释放。
- 数字页码随滚动更新，支持输入页码与回车跳转，校验有效范围。未确认下载目录时先选择目录，取消不创建任务。
- 指定 store tile 用于 Linux 图标和页眉；KDE 标题栏的旧桌面入口覆盖问题已有记录，旧安装入口由用户清理。

## 实际验证

前端／工具 16 组通过，类型检查无错误或警告。容器 Release 默认 727 项／全特性 767 项通过（各 13 忽略），fmt 和严格 Clippy 通过；打包辅助测试 6 项通过。页码输入／滚动 23 项、窄窗／历史／标签／下载目录 28 项原生断言通过。

最终包 169 个 ELF、493 个文件及 31 个链接来源／ABI 审计无失败，排除 TinySPARQL、Tracker、未使用 TIFF／JBIG。Ubuntu 22.04 Xvfb 可见窗口与免 FUSE启动、KDE Wayland/FUSE、X11/免 FUSE 的 WebKit、依赖映射和数据库核验通过；KDE 两条探测未单独记录原生可见状态，原生 UI 呈现证据来自对应独立 WebKit 场景。包内钱包助手的独立随机条目保存／读取／删除通过，未读取真实凭证。源码附件 499 个文件、交付校验 186 个文件通过。

## 数据与限制

正式数据默认 `~/.local/share/io.github.ChasYuan.animewallpaper/`，预览缓存默认 `~/.cache/io.github.ChasYuan.animewallpaper/`；凭证由系统钱包管理。仓库 `.tools/trial-data` 不自动导入。具体位置见 [隐私说明](docs/PRIVACY.md)。

升级前正常退出并保留旧包、备份完整数据和外部下载。SQLite 结构未变，但 1.0.2 新投稿者查询不兼容旧版严格解析，回退须恢复升级前备份并另存新数据，见 [恢复指南](docs/UPGRADE_RECOVERY.md#102-的登录与查询兼容性)。

GNOME、其他发行版、完整实体输入／输入法、下载／系统打开／恢复窗口与长程资源占用仍有未验范围；真实账号重启、钱包锁定／拒绝和完整账号切换尚待实测。Konachan、macOS 与壁纸未开放。图标素材未附独立再分发许可，维持本机个人与私有仓库范围。待验事项见 [TODO](TODO.md)。
