#!/usr/bin/env python3
"""由验证证据文件名与 JSON 元数据生成 docs/validation/README.md。

规则：文件名必须带 `YYYY-MM-DD`；按前缀归入领域；按日期倒序。
未识别的文件进入“其他”，并在命令输出中列出，便于补充映射。
时间线原文保留在 CHRONOLOGY.md，不被本工具改写。

用法： python3 scripts/build_validation_index.py [--check]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIR = ROOT / "docs" / "validation"
OUT = DIR / "README.md"
SKIP = {"README.md", "CHRONOLOGY.md"}

DOMAINS: list[tuple[str, str]] = [
    ("账号与同步", r"^(account-|identity-|sync-|auth-simulation|viewer-account)"),
    ("下载与目录", r"^(download|external-download|directory-read-order|large-download|range-contract)"),
    ("本地数据", r"^(local-|favorite-|history-list|view-history|saved-drafts|saved-post|saved-reopen|storage)"),
    ("恢复与启动", r"^(database-|backup-|recovery-|startup-|resume-)"),
    ("稳定与性能", r"^(performance-|stability-|action-frames|allocator-|image-cohort|image-ready|image-visibility|queue-instrumentation|mapping-residency|pas-observation|transport-path-observation|cache-isolation|cache-model|live-grid|live-entry|measurement-preflight)"),
    ("查询、搜索与标签", r"^(query-|dual-path|pagination|area|aspect-range|dimensions|order|ratio|score|tag-|search-history|saved-search|saved-tag-search|saved-reconcile|home-search|popular-|links|lookup-webpage|api-v2|source-probe|source-numeric)"),
    ("查看、预览与界面", r"^(preview-|viewer-|virtual-grid|grid-|image-|layout-ui|display-settings|composition-input|ui-|sample-|original-|jpeg-|variants|help-variants)"),
    ("工程、构建与交付", r"^(m0-prototype|linux-kde|documentation|trial|running-build|final-local-package|local-trial-package|release-guides|frontend-bundle|third-party|dependency-|license-|system-runtime|native-license|instance-|lifecycle|window-close|final-window|security-|desktop-|storage-2026)"),
]

DATE_RE = re.compile(r"(20\d{2}-\d{2}-\d{2})")


def domain_of(stem: str) -> str:
    for name, pattern in DOMAINS:
        if re.match(pattern, stem):
            return name
    return "其他"


def collect() -> tuple[dict[str, list[tuple[date, str, Path, str]]], list[str]]:
    groups: dict[str, list[tuple[date, str, Path, str]]] = {}
    unknown: list[str] = []
    for path in sorted(DIR.iterdir()):
        if path.name in SKIP or path.suffix not in (".md", ".json"):
            continue
        match = DATE_RE.search(path.name)
        if not match:
            unknown.append(path.name)
            continue
        stamp = date.fromisoformat(match.group(1))
        stem = path.stem
        kind = "报告" if path.suffix == ".md" else "结构化证据"
        groups.setdefault(domain_of(stem), []).append((stamp, path.name, path, kind))
    return groups, unknown


def render() -> str:
    groups, unknown = collect()
    total = sum(len(v) for v in groups.values())
    lines = [
        "# 验证记录索引",
        "",
        "本页由 `scripts/build_validation_index.py` 从 `docs/validation/` 的文件名与元数据生成，**不要手工编辑**。",
        "按领域分组、日期倒序；每条证据的具体结论、方法与限制在文件内。带日期的时间线原文（含旧维护规则）见 [CHRONOLOGY](CHRONOLOGY.md)。",
        "",
        f"共 {total} 份证据：{', '.join(f'{k} {len(v)}' for k, v in sorted(groups.items()))}。",
        "",
        "证据边界：离线／模拟、真实源站、可见桌面与跨平台分别成立；旧报告的“待做”不代表当前状态，当前任务见 [TODO](../../TODO.md)。",
        "",
    ]
    for name in [d for d, _ in DOMAINS] + ["其他"]:
        items = groups.get(name)
        if not items:
            continue
        lines += [f"## {name}", "", "| 日期 | 证据 | 类型 |", "| --- | --- | --- |"]
        for stamp, filename, path, kind in sorted(items, key=lambda x: (x[0], x[1]), reverse=True):
            lines.append(f"| {stamp} | [{filename}]({filename}) | {kind} |")
        lines.append("")
    if unknown:
        lines += ["## 未识别（缺少日期或前缀）", ""]
        lines += [f"- `{name}`" for name in sorted(unknown)]
        lines.append("")
    lines += [
        "## 维护规则",
        "",
        "- 新证据文件名以 `主题-YYYY-MM-DD.json|md` 命名；同一天可加后缀，但必须保留日期。",
        "- 新领域在 `scripts/build_validation_index.py` 的 `DOMAINS` 中登记，否则落入“其他”。",
        "- 重新生成：`python3 scripts/build_validation_index.py`；`--check` 只比较不写入，供检查使用。",
        "",
    ]
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = render()
    if args.check:
        current = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if current != content:
            print("索引与当前证据不一致，请重新生成", file=sys.stderr)
            return 1
        print("索引一致")
        return 0
    OUT.write_text(content, encoding="utf-8")
    groups, unknown = collect()
    print(f"已生成 {OUT}，{sum(len(v) for v in groups.values())} 份证据")
    if unknown:
        print("未识别文件：", ", ".join(sorted(unknown)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
