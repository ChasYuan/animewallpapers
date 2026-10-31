# 2026-10-28 文档整理溯源

本次整理只改文档，不改源码、测试与配置。被重写或修订的文件均有逐字节归档；任务正文移入附录时保留原文，仅增加锚点并修正相对链接路径。

## 文件对照

| 文件 | 整理前 SHA-256 | 归档 | 整理后 SHA-256 | 操作 |
| --- | --- | --- | --- | --- |
| TODO.md | `c79b16be816d8b6a879a9143139aa67df47fc49ead3d92ef026d060505389995` | `TODO.before-reorg.md.txt` | 见 `reorg-manifest.json` | §4 正文逐字移入 `docs/TODO_DETAILS.md`；§2／§7 压缩；新增 39 行矩阵与 A／B／C 任务卡 |
| README.md | `027a8f7fb08e651eee85397ac66e445fe8b0b3e68ab856774503c0a755888b4b` | `README.before-reorg.md.txt` | 同上 | 重写为入口与命令；检查表与关键节点表保留 |
| docs/TRIAL.md | `43867f10b404db8887c037d6e301d2a170144895179d6edbe368e28ee9aa6dbd` | `TRIAL.before-reorg.md.txt` | 同上 | 重写为使用说明；开发状态移出 |
| docs/validation/README.md | `0bd494c37142fd12f7593ddf6aed0403d285f28830e7effc83eea2de4816c8c5` | `validation-README.before-reorg.md.txt` | 同上 | 原文逐字节存为 `docs/validation/CHRONOLOGY.md`；README 改为生成索引 |
| AGENTS.md | 见 manifest | `AGENTS.before-reorg.md.txt` | 同上 | 增加 STATUS 入口；收尾规则改为 STATUS＋TODO_DETAILS；登记快照替代提交 |
| REFERENCE_REQUIREMENTS.md | `f23b4dea65bc61d9b8a72acc59b0c7086a2a9dbff358ec3194386d4a25dffb9b` | `REFERENCE_REQUIREMENTS.before-reorg.md.txt` | 同上 | 新增 2026-10-28 写回值域决定；正文同步 0／3 与 1/2 不支持 |

`reorg-manifest.json` 是机器可读版本，包含每个文件的原摘要、新摘要与操作列表；`scripts/check_doc_preservation.py` 以它为准校验。

## 未改写但已核对

- `docs/DEVELOPMENT_LOG.md`：append-only，正文未动，仅在末尾追加本轮一条。
- `docs/ARCHITECTURE.md`：**本轮未改**。带日期的验收叙事仍在其中，去日期化列入后续整理；不删除任何内容。
- `CHANGELOG.md`：未改。当前只到 0.1.0／2026-10-26，未覆盖 27–28 日改动；按计划在候选节点由 manifest 与日志生成。
- `docs/DEVELOPMENT_REVIEW.md`、`docs/UI_ALIGNMENT.md`、`docs/DEVELOPMENT_BASELINE.md`：未改。

## 已发现并保留的口径差异

整理不擅自“修正”历史事实，差异并列保留：

1. **进度**：TODO 原文一处写“加权参考约 75%”，另一处报 70%。现于第 7 节明示为“约 75% 加权，对写回与集成缺口保守折减后报约 70%”，未改动数值。
2. **产物身份**：README／TRIAL 曾称 E／D 为当前包，TODO 又记普通 Release `d0ab…`。STATUS 用一张表并列三种身份（E 包、未归档普通程序、未打包工作区）。
3. **CHANGELOG 滞后**：只到 10-26，未覆盖 27–28 日改动；未补写，避免与候选绑定冲突。
4. **重复证据段**：整理前 TODO 中“JPEG 原文件 16MiB……整项仍未验收”在 M3-02／M3-03／M5-02 重复三次。详情附录保留原样，矩阵不再重复。
5. **旧章节引用**：任务原文中的“第 2／6 节”指整理前 TODO；详情附录已加注对应 STATUS 与当前 TODO。
6. **额度与交接**：旧 TODO 第 2 节的额度百分比与多轮交接只作历史，已归档，不进入 STATUS。

## 快照与回退

- 整理前快照：`.tools/snapshots/2026-10-28-reorg-before`，907 文件，归档 SHA-256 `66d3f6065476c3c2a7da64bd1b783eaf5afd48d69c79a7ba5364271418635276`。
- 整理后快照：`.tools/snapshots/2026-10-28-reorg-after`。
- 校验：`python3 scripts/snapshot_worktree.py --verify <目录>`；恢复：`--output <目录> --restore-to <空目录>`。
- 已知工具缺口：整理前快照未包含根目录的 `REFERENCE_REQUIREMENTS.md` 与 `SOURCE_ADAPTER_REVIEW.md`（当时文件清单遗漏）。前者已单独从整理前状态归档并校验，后者本轮未改；快照工具已补入这两项，整理后快照起完整覆盖。

## 校验结果

`python3 scripts/check_doc_preservation.py` 覆盖：归档逐字节一致、详情附录逐行来自原文（92 行）、39 个任务与 3 个完成项一致、Markdown 相对链接可解析、README 被引用锚点存在、源码与配置相对整理前快照未变化。
