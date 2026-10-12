# Git 与CI开发记录

文档整理基准：2026-10-12。本节是本轮本地只读状态，不是新fetch后的远端事实；任务完成以[TODO](../TODO.md)和[验证索引](validation/README.md)为准。原首次上传全文保存在[历史快照](history/2026-10-12/docs__GIT_PROGRESS.md.txt)。

## 本轮本地状态

- 分支codex/prototype-progress，HEAD为1de0fa8；本地origin/codex/prototype-progress引用相对落后2个提交。未fetch／查询当前GitHub，不宣称远端实时状态。
- HEAD之前两个本地功能提交：1d6aa80（M1预览／M2搜索）、1de0fa8（搜索／本地数据流程）。当前仍有大量已跟踪修改与未跟踪的代码／验证／试用资料，文档整理保留它们，不提交／暂存／推送。
- 远端配置origin为https://github.com/ChasYuan/animewallpaper.git。2026-10-10上传时记录仓库为私有；本轮未核验当前可见性、保护规则／凭据或main。
- 已存在GitHub Actions工作流：Linux ubuntu-24.04与macos-26矩阵，类型／前端测试／离线Rust／静态检查／原生no-bundle Release。这是配置，不能视为远端两平台构建已通过，不能替代实机验收。
- 工作流最小contents:read，第三方action固定SHA；CI不访问真实账号、源站或写收藏。宿主系统安装只出现在临时Linux runner配置，本轮不改工作流。

## 已确认的首次上传（2026-10-10历史事实）

仓库[ChasYuan/animewallpaper](https://github.com/ChasYuan/animewallpaper)，开发分支codex/prototype-progress；已上传[60dbaa013b5b01c9547eba5ff5e28f21d2b6eb18](https://github.com/ChasYuan/animewallpaper/commit/60dbaa013b5b01c9547eba5ff5e28f21d2b6eb18)，70文件的M0／M1原型与配置／锁／验证资料。上传时main未合并，未发布。

上传通过GitHub连接器，命令行HTTPS Git当时未配置凭据；连接器授权不等于CLI已登录。上传后远端文件树与本地暂存树SHA均2e6f80119e4efa214b2098421d234513647f3cae，分支指向一致，工作区当时干净、diff检查和fsck通过；这些不是今天工作区状态。

[首次Actions运行](https://github.com/ChasYuan/animewallpaper/actions/runs/38061688242)记录时in_progress、conclusion:null。本轮未查询最终结果，不重复宣称CI通过。

## 后续记录方式

每次Git操作核对当前分支／diff／提交／远端；更新本节时注明是否fetch或查GitHub及时间。明确记录提交SHA、授权操作、验证边界、同步结果和未提交内容；不要把本地测试自动写成CI成功。推送／合并／标签／发行依现有明确授权，created PR按客户端要求附加。

阶段产物在.tools忽略目录，记录摘要与使用说明即可；不提交工具链／运行数据库／凭据／图片正文。当前开发内容与日期经过见[开发日志](DEVELOPMENT_LOG.md)。
