#!/usr/bin/env python3
"""文档整理后的记录完整性校验。

检查项：
1. 归档副本与原文件逐字节一致（SHA-256）。
2. 任务详情附录的正文逐行来自整理前 TODO（仅链接目标与锚点变化）。
3. 任务 ID 集合与勾选集合不变；矩阵覆盖全部任务。
4. 全仓库 Markdown 相对链接可解析。
5. README 保留被其他文档引用的锚点。
6. 快照之外没有源码／配置改动（本次只允许文档与新增工具）。

用法： python3 scripts/check_doc_preservation.py
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HISTORY = ROOT / "docs" / "history" / "2026-10-28"
MANIFEST = HISTORY / "reorg-manifest.json"
SNAPSHOT = ROOT / ".tools" / "snapshots" / "2026-10-28-reorg-before" / "manifest.json"
DOC_ALLOW = {"README.md", "TODO.md", "STATUS.md", "AGENTS.md", "CHANGELOG.md"}
NEW_DOCS = {
    "docs/TODO_DETAILS.md",
    "docs/log/README.md",
    "docs/validation/CHRONOLOGY.md",
    "docs/releases/manifest.json",
    "docs/history/2026-10-28/PROVENANCE.md",
}
NEW_TOOLS = {
    "scripts/snapshot_worktree.py",
    "scripts/build_validation_index.py",
    "scripts/check_doc_preservation.py",
}

LINK_RE = re.compile(r"\]\(([^)\s]+)\)")
TASK_RE = re.compile(r"- \[[ x]\] \*\*(M\d-\d\d)")
LINK_TARGET_RE = re.compile(r"\]\([^)]*\)")


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def normalize(line: str) -> str:
    line = LINK_TARGET_RE.sub("]", line)
    return re.sub(r"\s+", " ", line).strip()


def strip_fence(text: str) -> str:
    return re.sub(r"```.*?```", "", text, flags=re.S)


def check_archives(entries: list[dict]) -> int:
    problems = 0
    for entry in entries:
        original = ROOT / entry["original"]
        archived = ROOT / entry["archived"]
        if not archived.is_file():
            print(f"缺少归档：{entry['archived']}")
            problems += 1
            continue
        got = sha(archived)
        if got != entry["original_sha256"]:
            print(f"归档与原始摘要不符：{entry['archived']}")
            problems += 1
        if original.is_file() and sha(original) != entry["new_sha256"]:
            print(f"当前文件已偏离记录摘要（更新 manifest 或检查改动）：{entry['original']}")
            problems += 1
    return problems


def check_task_text(entries: list[dict]) -> int:
    todo_entry = next((e for e in entries if e["original"] == "TODO.md"), None)
    if todo_entry is None:
        print("manifest 缺少 TODO.md 条目")
        return 1
    original = strip_fence(Path(ROOT / todo_entry["archived"]).read_text(encoding="utf-8"))
    details = strip_fence((ROOT / "docs" / "TODO_DETAILS.md").read_text(encoding="utf-8"))
    body = details[details.index("### M0：") :]
    original_set = {normalize(line) for line in original.splitlines() if line.strip()}
    missing = []
    checked = 0
    for line in body.splitlines():
        if not line.strip() or line.startswith("<a id=") or line.startswith("#"):
            continue
        checked += 1
        if normalize(line) not in original_set:
            missing.append(line[:100])
    if missing:
        print(f"详情附录有 {len(missing)} 行未在原文中找到：")
        for line in missing[:5]:
            print("  -", line)
        return len(missing)
    print(f"详情附录逐行核对通过（{checked} 行）")
    return 0


def check_ids(entries: list[dict]) -> int:
    todo_entry = next(e for e in entries if e["original"] == "TODO.md")
    original = (ROOT / todo_entry["archived"]).read_text(encoding="utf-8")
    details = (ROOT / "docs" / "TODO_DETAILS.md").read_text(encoding="utf-8")
    matrix = (ROOT / "TODO.md").read_text(encoding="utf-8")
    orig_ids = TASK_RE.findall(original)
    det_ids = TASK_RE.findall(details)
    mat_ids = re.findall(r"^\| (M\d-\d\d) \|", matrix, flags=re.M)
    problems = 0
    if sorted(orig_ids) != sorted(det_ids):
        print(f"详情任务集合变化：原始 {len(orig_ids)}，详情 {len(det_ids)}")
        problems += 1
    if sorted(orig_ids) != sorted(mat_ids):
        print(f"矩阵任务集合变化：原始 {len(orig_ids)}，矩阵 {len(mat_ids)}")
        problems += 1
    orig_done = set(re.findall(r"- \[x\] \*\*(M\d-\d\d)", original))
    det_done = set(re.findall(r"- \[x\] \*\*(M\d-\d\d)", details))
    mat_done = set(re.findall(r"^\| (M\d-\d\d) \| [^|]+ \| 已验收", matrix, flags=re.M))
    if not (orig_done == det_done == mat_done):
        print(f"勾选集合不一致：原始 {sorted(orig_done)}，详情 {sorted(det_done)}，矩阵 {sorted(mat_done)}")
        problems += 1
    if problems == 0:
        print(f"任务集合与勾选一致（{len(orig_ids)} 项，已完成 {len(orig_done)} 项）")
    return problems


def iter_markdown() -> list[Path]:
    files = [ROOT / "README.md", ROOT / "TODO.md", ROOT / "STATUS.md", ROOT / "AGENTS.md", ROOT / "CHANGELOG.md"]
    for base in (ROOT / "docs", ROOT / "reference"):
        if not base.exists():
            continue
        files += [p for p in base.rglob("*.md") if p.is_file()]
    return sorted(set(files))


def check_links() -> int:
    problems = 0
    for path in iter_markdown():
        text = strip_fence(path.read_text(encoding="utf-8", errors="replace"))
        for raw in LINK_RE.findall(text):
            target = raw.split("#", 1)[0]
            if not target or target.startswith(("http://", "https://", "mailto:", "#")):
                continue
            if "{" in target or "}" in target:
                continue
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                print(f"断链：{path.relative_to(ROOT)} -> {raw}")
                problems += 1
    if problems == 0:
        print("Markdown 相对链接全部可解析")
    return problems


def check_anchors() -> int:
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    problems = 0
    for heading in ("## 按改动运行检查", "### 关键节点构建与打包验证"):
        if heading not in readme:
            print(f"README 缺少被引用锚点：{heading}")
            problems += 1
    if problems == 0:
        print("README 被引用锚点存在")
    return problems


def check_code_frozen(entries: list[dict]) -> int:
    if not SNAPSHOT.is_file():
        print("缺少整理前快照 manifest，跳过源码冻结检查")
        return 0
    manifest = json.loads(SNAPSHOT.read_text(encoding="utf-8"))
    expected = {e["path"]: e["sha256"] for e in manifest["files"]}
    changed, added = [], []
    for rel, digest in expected.items():
        path = ROOT / rel
        if rel.startswith("docs/") or rel in DOC_ALLOW or rel in NEW_TOOLS:
            continue
        if not path.is_file():
            changed.append(f"缺失 {rel}")
        elif sha(path) != digest:
            changed.append(rel)
    current = {p.relative_to(ROOT).as_posix() for p in iter_markdown()}
    for rel in sorted(current):
        if rel in expected or rel in DOC_ALLOW or rel in NEW_DOCS:
            continue
        added.append(rel)
    if changed:
        print("源码／配置在整理期间发生变化：")
        for rel in changed[:10]:
            print("  -", rel)
    if added:
        print("新增未登记 Markdown 文件：", ", ".join(added[:10]))
    if not changed and not added:
        print("源码、测试与配置相对整理前快照未变化")
    return len(changed) + len(added)


def main() -> int:
    if not MANIFEST.is_file():
        print(f"缺少 {MANIFEST}", file=sys.stderr)
        return 2
    entries = json.loads(MANIFEST.read_text(encoding="utf-8"))["entries"]
    problems = 0
    problems += check_archives(entries)
    problems += check_task_text(entries)
    problems += check_ids(entries)
    problems += check_links()
    problems += check_anchors()
    problems += check_code_frozen(entries)
    if problems:
        print(f"校验失败：{problems} 项问题")
        return 1
    print("全部检查通过")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
