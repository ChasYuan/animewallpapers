# Git 与CI开发记录

更新：2026-10-16。最新GitHub同步见下方；文档整理时的本地状态保留为历史快照。任务完成以[TODO](../TODO.md)和[验证索引](validation/README.md)为准。原首次上传全文保存在[历史快照](history/2026-10-12/docs__GIT_PROGRESS.md.txt)。

## 2026-10-16：全部本地修改提交与GitHub同步

- 用户明确授权提交全部本地修改并推送；本次包含399个候选文件，覆盖源码、016–018迁移、测试／测量脚本、CI、锁文件、项目规则、规划／开发文档、许可证原文及脱敏验证记录。不沿用10月14日仅上传必要代码的排除范围；项目工具链、缓存、运行数据和构建产物仍按忽略规则排除。
- 通过GitHub插件实查仓库仍为私有且具备push权限；目标为既有`codex/prototype-progress`。本轮读取的远端头为`d844234901aa3be31ae6f5aed968b9eb66dc2297`，树`5d850fc005cbd4d727f1b6c4078b092d6831c16f`与本地原HEAD `85c81677ccfc0b782b5833423b7ef3dd758a5423`完全相同。两端历史SHA不同，继续保留双方历史，通过插件创建Git对象、以实时远端头为父提交，并使用expected_sha及非强制更新；不改共享凭据，不合并main或公开发行。
- 本轮重跑类型检查（0错误／警告）、111项前端测试、141项工具测试、Rust fmt、全目标／全特性严格Clippy、558项普通离线Rust测试（12项ignored），均通过；项目内glib副本来源完整性核对通过。日志位于`.tools/runtime/github-all-frontend-2026-10-16.log`与`.tools/runtime/github-all-rust-2026-10-16.log`，不随源码提交。候选敏感模式已逐项核对，命中均为测试反例或检查请求不含凭据的断言。
- 追加589项smoke特性离线Rust测试（12项ignored）及2项优化版glib回归通过，日志为`.tools/runtime/github-all-smoke-2026-10-16.log`；优化编译仍有上游glib警告，未修改第三方源码消除警告。暂存差异的空白提示仅涉及许可证合订原文及vendor/glib/LICENSE中的原有CRLF／行末空白／末尾空行，为保持原文字节与来源校验而保留；其余候选文件通过差异空白检查。
- 399个文件已保存为本地提交`83992e8b2da07bc9c6fd194ccdff6e80e8265474`；通过插件上传后创建[远端提交19ac2cb](https://github.com/ChasYuan/animewallpaper/commit/19ac2cb0bcad4678472fc40433730e2bd4a0a937)，以原远端头为父。上传所得树`2d9401feffde2cc7d1b00cb3d832f1410e9b273f`与本地提交树完全一致，未丢弃任一方既有历史。本节记录作为单独文档提交接续上传，再使用expected_sha／非强制更新开发分支；最终分支头与回读结果见聊天回执，Git对象创建不等于分支已经更新。
- 本轮本地工作树在主提交后干净；同步记录提交后再次核对。没有重跑真实源站、GUI、生产写回或跨平台验收，本地通过不代表远端CI通过；未重新构建普通Release，沿用既有产物及其验收边界。
- 本轮仅保存和同步已有成果，不提升功能进度；沿用TODO第7节本机P0约65%、长期目标约50%、22–38有效工作日／每日6小时／低置信度基线。任务交接与未验项仍以TODO为准。

## 2026-10-14：必要代码提交与GitHub同步

- 用户授权提交全部变更中的必要代码并推送；筛选119个文件，包含应用源码、010–015迁移、夹具、测试／验证脚本、CI、依赖清单／锁及必要许可证声明。70个规划、规则、日志、专项报告与测量回执文件保留在工作区；本节也只在本地记录，没有追加文档提交。工具、运行数据与构建产物继续忽略。
- 本地提交`85c81677ccfc0b782b5833423b7ef3dd758a5423`；通过GitHub插件，以实时远端`af3c60ecd86fba1e53ad92451643e75f0e19b327`为父提交，创建[远端d844234](https://github.com/ChasYuan/animewallpaper/commit/d844234901aa3be31ae6f5aed968b9eb66dc2297)，使用expected_sha及非强制更新`codex/prototype-progress`。回读分支头与提交确认成功，远端树`5d850fc005cbd4d727f1b6c4078b092d6831c16f`与本地提交树完全一致。
- CLI联网只读核验仍缺HTTPS凭据；没有配置共享凭据、强推、重写双方历史、合并main或发布。插件同步产生不同SHA，既有本地提交内容已在此前远端树中，本轮加入筛选后的全部必要变化；原本地提交历史保留。本地origin引用没有fetch更新，ahead／behind不是实时远端状态。
- 本轮检查：类型检查、91项前端测试、59项工具测试、候选Python／JavaScript语法与JSON解析、许可证锁摘要、差异空白和敏感模式核对通过；Rust fmt、全目标／全特性严格Clippy、439项完整离线Rust测试（5项ignored）及普通Linux no-bundle Release通过。日志保留于`.tools/runtime/github-submit-frontend-2026-10-14.log`与`.tools/runtime/github-submit-rust-2026-10-14.log`。没有重跑真实源站、GUI、生产写回或跨平台验收，也未将本地通过记为远端CI通过。
- 本轮仅保存／同步已有实现，不增加功能进度；沿用TODO第7节约60%本机P0、约45%长期目标及22–38有效工作日的低置信度基线，当前任务和阻碍仍以TODO为准。

## 2026-10-12：授权提交与GitHub同步

- 用户明确授权提交全部本地修改并推送。通过GitHub插件核对仓库ChasYuan/animewallpaper为私有、具备push权限，目标为既有codex/prototype-progress；没有合并main、创建PR或公开发行。
- 初始110条状态路径含同一路径删除状态重复计数，实际提交109个不同文件；排除.tools、node_modules、构建／试用包、运行数据库及缓存。经核对的路径逐项暂存，差异空白和敏感内容模式扫描通过，没有发现候选秘密。
- 本地提交`d4f78df7016850876680129caadef526b61d2323`包含源站元数据／补全回退、真实预览诊断、下载写盘基础、试用名称／图标及文档整理；任务覆盖M0-03、M1、M2、M3-02／03、M5-05相关部分，不提升未验功能状态。
- 本轮真实核对的远端头为`1f7c0c658a502e5694b839ac9079aa5bb1e7e33c`；其树`f2e56b0549f4d1b3eb906abeb27b79d7f0f777ee`与本地`1d6aa80`一致，但作者元数据／提交SHA不同。本地origin引用此前陈旧，不能据“ahead 2”断定实时远端状态。
- 命令行Git在沙箱内无法解析主机，获准联网只读核对后缺少HTTPS凭据；未配置新凭据或修改全局Git。改用已连接GitHub插件上传Git对象，以原远端头为父、expected_sha校验和非强制更新分支。
- GitHub提交[67ea64e](https://github.com/ChasYuan/animewallpaper/commit/67ea64e96ee1bdfa1c4b949042936ca25adfe324)已回读确认；树为`90f8e03bd79fdc67fabfa1db84037c5437e4a159`，与本地d4f78df完全相同。上传涵盖相对真实远端树的181个路径变化，包含此前只在本地的1de0fa8搜索／本地数据工作，不只上传本轮109个文件。
- 本记录随独立文档提交接续上传；其最终SHA在聊天交付中给出，避免文件引用自身提交造成循环。两端提交身份／父历史不同，文件树一致不代表提交SHA相同；保留原本地提交，不重写或丢弃历史。

### 本轮实际检查

`npm run check`零错误／警告，全部7组前端测试通过；`test:performance`6项、`test:validation`6项通过。Rust fmt、全目标／全特性严格clippy、216项离线测试（177单元＋9身份模拟＋30查询契约）、Vite及普通Linux no-bundle Release通过。使用现有项目工具链／锁，没有安装依赖；没有重跑真实源站／可见交互／其他平台验收。GitHub Actions结果不能由本地通过推断。

### 后续Git接续

GitHub插件同步内容的提交SHA与本地提交SHA分别记录，不能假装普通`git push`已完成或两端历史已一致。后续CLI凭据就绪时，先fetch并比较历史／树，在保留双方历史的前提下整合；不要直接force push、reset或rebase来消除差异。若仍用插件上传，先读取真实远端头和树，核对当前本地变化后用expected_sha／非强制更新，防止覆盖他人后续提交。

## 文档整理时的本地状态（上传前历史）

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

开始任务及提交／分支／远端操作前核对相应Git状态；连续本地编辑复用未变化的历史与远端信息，不为本地检查例行fetch，暂存前仍核对明确路径与diff。实际提交／同步等Git事实变化时更新本节，注明是否fetch或查GitHub及时间。明确记录提交SHA、授权操作、验证边界、同步结果和未提交内容；不要把本地测试自动写成CI成功。推送／合并／标签／发行依现有明确授权，created PR按客户端要求附加。

阶段产物在.tools忽略目录，记录摘要与使用说明即可；不提交工具链／运行数据库／凭据／图片正文。当前开发内容与日期经过见[开发日志](DEVELOPMENT_LOG.md)。
