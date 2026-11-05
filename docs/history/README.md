# 文档历史快照

这些文件保存重大文档整理前已有入口的全文，供查证旧决定、逐轮经过、命令和历史验收要求；它们不作为当前执行清单。当前入口为[README](../../README.md)、[STATUS](../../STATUS.md)、[TODO](../../TODO.md)、[开发日志](../DEVELOPMENT_LOG.md)与[验证索引](../validation/README.md)。

## 2026-11-04 交付状态与开发规范审视

将当前状态与待办从逐轮经过中分离，开发指南改为优先Electron入口，规则移除重复进展和安装／检查细则。整理前工作区全文保留：[STATUS](2026-11-04-review/STATUS.md.before-review.md.txt)、[TODO](2026-11-04-review/TODO.md.before-review.md.txt)、[AGENTS](2026-11-04-review/AGENTS.md.before-review.md.txt)、[开发指南](2026-11-04-review/docs__DEVELOPMENT.md.before-review.md.txt)，字节数与摘要见[清单](2026-11-04-review/manifest.json)。历史相对链接仅供追溯；程序、用户数据及原始验证记录未改变。

## 2026-11-01 Konachan优先级与文档整理

用户确认接受现有5分钟采样，保留Tauri主界面／yande.re与Konachan Electron角色，暂不迁移，优先补齐Konachan功能和正式交付。当前任务统一到TODO，规范与路标引用其完成条件；STATUS和TRIAL突出当前程序，不并列多个“最新候选”。

整理前原文保留：[状态](2026-11-01/STATUS.before-konachan-priorities.md.txt)、[试用指南](2026-11-01/TRIAL.before-konachan-priorities.md.txt)、[源站审视](2026-11-01/SOURCE_ADAPTER_REVIEW.before-konachan-priorities.md.txt)。这些快照保留当时相对链接，仅用于追溯；摘要与原路径见[清单](2026-11-01/konachan-priorities-archive.json)。既有验证JSON、冻结程序、数据与发行记录不改写。

## 2026-10-31 正式版仓库整理

当前入口已统一到 1.0.1；开发日志、旧任务详情和审查文档压缩为结论，旧任务原文仍在本目录快照中。下述各节记录历史整理当时的文件去向，不保证仍为当前内容。日期验证证据与发行身份保留原位置。

## 2026-10-31 改为日常试用迭代

用户取消开发进度展示与默认工期汇报。日常入口改为精简的 STATUS／TODO／README，旧 M0–M5 和估算不再作为当前计划。整理前全文保留：[TODO](2026-10-31/TODO.before-iteration.md.txt)、[规则](2026-10-31/AGENTS.before-iteration.md.txt)、[README](2026-10-31/README.before-iteration.md.txt)、[STATUS](2026-10-31/STATUS.before-iteration.md.txt)；字节摘要见 [归档清单](2026-10-31/iteration-archive.json)。任务详情及领域证据原位置保留，既有 ID 可继续查询。

## 2026-10-29架构与首版开发规范整理前原文

[ARCHITECTURE完整原文](2026-10-29/ARCHITECTURE.before-delivery-rules.md.txt)逐字节保存本轮整理前版本；其中逐日记录及旧“待接入”用于追溯，不代表当前能力。当前[架构说明](../ARCHITECTURE.md)收敛为模块地图、调用链与不变式，修正迁移、受控写回、下载变体／目录和镜像容量的旧口径。原文与上一轮收尾快照delivery-state-after中的同文件核对一致；其他历史与专项证据未改。

## 2026-10-28状态整理前原文

本次把“当前状态”从 TODO 与多处叙述中拆出，新增 [STATUS](../../STATUS.md)；TODO 改为任务矩阵，任务长文移入 [TODO_DETAILS](../TODO_DETAILS.md)；验证索引改为由脚本生成，时间线原文保留为 [CHRONOLOGY](../validation/CHRONOLOGY.md)。

| 原文件 | 完整快照 | 当前去向 |
| --- | --- | --- |
| TODO.md | [TODO.before-reorg.md.txt](2026-10-28/TODO.before-reorg.md.txt) | 矩阵＋任务卡；任务正文在 [TODO_DETAILS](../TODO_DETAILS.md) |
| README.md | [README.before-reorg.md.txt](2026-10-28/README.before-reorg.md.txt) | 入口与命令文档 |
| docs/TRIAL.md | [TRIAL.before-reorg.md.txt](2026-10-28/TRIAL.before-reorg.md.txt) | 使用说明 |
| docs/validation/README.md | [validation-README.before-reorg.md.txt](2026-10-28/validation-README.before-reorg.md.txt) | 原文＝[CHRONOLOGY](../validation/CHRONOLOGY.md)；README 为生成索引 |
| AGENTS.md | [AGENTS.before-reorg.md.txt](2026-10-28/AGENTS.before-reorg.md.txt) | 增加 STATUS 入口与快照规则 |
| REFERENCE_REQUIREMENTS.md | [REFERENCE_REQUIREMENTS.before-reorg.md.txt](2026-10-28/REFERENCE_REQUIREMENTS.before-reorg.md.txt) | 新增写回值域决定 |

逐文件摘要、操作与已知口径差异见 [PROVENANCE](2026-10-28/PROVENANCE.md)，机器可读清单见 [reorg-manifest.json](2026-10-28/reorg-manifest.json)，字节校验用同目录 `SHA256SUMS`。整理前/后的工作区快照在 `.tools/snapshots/2026-10-28-reorg-{before,after}`。

## 2026-10-28额度交接整理前原文

[TODO第2节](2026-10-28/TODO-section-2-before-quota-handoff.md.txt)保留26至27日多轮交接、过期暂停与恢复安排，当前TODO已合并为本窗口状态和唯一接续入口；任务ID、验收、阶段证据与既有工作区未删除。历史内容不是当前计划。

## 2026-10-26交付审查整理前原文

[TODO批次交接与历史估算](2026-10-26/TODO-handoff-before-review.md.txt)保留第2／7节整理前叙述；[10月13日审查](2026-10-26/DEVELOPMENT_REVIEW-2026-10-13.md.txt)保留当时源码与检查结论。当前TODO缩短接续入口并保留原任务／权重／验收；当前审查已重新核对工作树，不再以旧性能优先建议覆盖后续范围决定。原文相对路径仅供追溯。

## 2026-10-18正式版计划调整前原文

[TODO全文](2026-10-18/TODO.before-release-plan.md.txt)保留本轮整理前工作区版本，包括多轮额度暂停、诊断交接和旧22–38工作日估算。当前TODO已按用户“正式版优先、性能后续调优、可美化界面”的决定重排；旧入口和门槛不作为当前计划。已有代码、原始验证及阶段包未因整理修改。

## 2026-10-12整理前原文

| 原入口 | 完整快照 | 当前职责 |
| --- | --- | --- |
| README.md | [README.md.txt](2026-10-12/README.md.txt) | 导航、当前可用范围及命令 |
| TODO.md | [TODO.md.txt](2026-10-12/TODO.md.txt) | 唯一任务、依赖与验收清单；逐轮经过转入开发日志 |
| REFERENCE_REQUIREMENTS.md | [REFERENCE_REQUIREMENTS.md.txt](2026-10-12/REFERENCE_REQUIREMENTS.md.txt) | R01–R25与范围决定 |
| SOURCE_ADAPTER_REVIEW.md | [SOURCE_ADAPTER_REVIEW.md.txt](2026-10-12/SOURCE_ADAPTER_REVIEW.md.txt) | 当前采用的源站契约及证据边界 |
| docs/ARCHITECTURE.md | [docs__ARCHITECTURE.md.txt](2026-10-12/docs__ARCHITECTURE.md.txt) | 实现／设计边界及约束 |
| docs/DEVELOPMENT_BASELINE.md | [docs__DEVELOPMENT_BASELINE.md.txt](2026-10-12/docs__DEVELOPMENT_BASELINE.md.txt) | 工具、数据目录与环境恢复 |
| docs/GIT_PROGRESS.md | [docs__GIT_PROGRESS.md.txt](2026-10-12/docs__GIT_PROGRESS.md.txt) | Git／CI事实，区分本地与远端 |
| docs/UI_ALIGNMENT.md | [docs__UI_ALIGNMENT.md.txt](2026-10-12/docs__UI_ALIGNMENT.md.txt) | 当前界面呈现及交互缺口 |

原文用`.txt`保存，避免旧相对链接被当作当前可导航入口；内容含当时尚缺、之后补齐、旧Flatpak与高刷目标等历史描述，阅读时结合记录日期和当前需求决定。既有[manifest.json](2026-10-12/manifest.json)记录原路径、快照名、字节数与摘要；本轮核对后提供[SHA256SUMS](2026-10-12/SHA256SUMS)，两者与8份快照一致。摘要只校验字节，不证明旧报告的功能或远端状态。

~~~bash
(cd docs/history/2026-10-12 && sha256sum -c SHA256SUMS)
~~~

日期验证报告、JSON及夹具保留原位置，没有搬迁或删减。以后只在大规模整理／必须保留原文时新增快照；日常开发经过写日志，实测写带日期报告，不生成重复任务清单。历史事实修正须另注日期和依据，不覆盖旧结果。
