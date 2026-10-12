# 文档历史快照

这些文件保存2026-10-12整理前已有入口的全文，供查证旧决定、逐轮经过、命令和历史验收要求；它们不作为当前执行清单。当前入口为[README](../../README.md)、[TODO](../../TODO.md)、[开发日志](../DEVELOPMENT_LOG.md)与[验证索引](../validation/README.md)。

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
