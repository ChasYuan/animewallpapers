#!/usr/bin/env python3
"""工作区快照与校验：在无提交授权时提供可回滚的检查点。

只读源码／文档／脚本与配置文件，排除构建产物、工具目录和本地数据。
快照包含：worktree.tar.zst、manifest.json、SHA256SUMS。

用法：
  python3 scripts/snapshot_worktree.py --label before-reorg
  python3 scripts/snapshot_worktree.py --verify .tools/snapshots/2026-10-28-before-reorg
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# 参与快照的顶层路径；不存在的自动跳过
INCLUDE_TOP = [
    "src",
    "backend",
    "desktop",
    "scripts",
    "docs",
    ".github",
    "reference",
]
INCLUDE_FILES = [
    "AGENTS.md",
    "README.md",
    "TODO.md",
    "STATUS.md",
    "ROADMAP.md",
    "CHANGELOG.md",
    "REFERENCE_REQUIREMENTS.md",
    "SOURCE_ADAPTER_REVIEW.md",
    "package.json",
    "package-lock.json",
    "tsconfig.json",
    "svelte.config.js",
    "vite.config.ts",
    "rust-toolchain.toml",
    "index.html",
    ".gitignore",
    ".node-version",
]
EXCLUDE_DIRS = {
    ".git",
    ".tools",
    "node_modules",
    "target",
    "dist",
    "__pycache__",
    ".vite",
}
EXCLUDE_SUFFIXES = (".log", ".pyc", ".pfx", ".pvk", ".key", ".pem")


def iter_files() -> list[Path]:
    files: list[Path] = []
    for top in INCLUDE_TOP:
        base = ROOT / top
        if not base.exists():
            continue
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = sorted(d for d in dirnames if d not in EXCLUDE_DIRS)
            for name in sorted(filenames):
                path = Path(dirpath) / name
                if path.suffix in EXCLUDE_SUFFIXES or name == ".env":
                    continue
                if name.startswith(".env.") and not name.endswith(".example"):
                    continue
                files.append(path.relative_to(ROOT))
    for name in INCLUDE_FILES:
        path = ROOT / name
        if path.is_file():
            files.append(path.relative_to(ROOT))
    return sorted(set(files))


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def git(*args: str) -> str:
    try:
        return subprocess.run(
            ["git", *args],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        ).stdout.strip()
    except (subprocess.CalledProcessError, FileNotFoundError):
        return ""


def create(label: str, output: Path) -> None:
    if output.exists():
        raise SystemExit(f"输出目录已存在，拒绝覆盖：{output}")
    output.mkdir(parents=True)
    files = iter_files()
    archive = output / "worktree.tar.zst"
    listing = output / "filelist.txt"
    listing.write_text("".join(f"{p.as_posix()}\n" for p in files), encoding="utf-8")
    subprocess.run(
        [
            "tar",
            "--zstd",
            "-cf",
            str(archive),
            "--files-from",
            str(listing),
        ],
        cwd=ROOT,
        check=True,
    )
    entries = []
    for rel in files:
        path = ROOT / rel
        entries.append(
            {
                "path": rel.as_posix(),
                "bytes": path.stat().st_size,
                "sha256": sha256(path),
            }
        )
    manifest = {
        "label": label,
        "created_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "root": str(ROOT),
        "git": {
            "branch": git("rev-parse", "--abbrev-ref", "HEAD"),
            "head": git("rev-parse", "HEAD"),
            "head_date": git("show", "-s", "--format=%cI", "HEAD"),
            "status_total": len(git("status", "--porcelain").splitlines()),
        },
        "archive": {
            "path": archive.name,
            "bytes": archive.stat().st_size,
            "sha256": sha256(archive),
        },
        "file_count": len(entries),
        "total_bytes": sum(e["bytes"] for e in entries),
        "files": entries,
    }
    (output / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
    )
    artifact_names = [archive.name, "manifest.json", listing.name]
    sums = "".join(f"{sha256(output / name)}  {name}\n" for name in artifact_names)
    (output / "SHA256SUMS").write_text(sums, encoding="utf-8")
    print(f"快照完成：{output}")
    print(f"文件 {manifest['file_count']} 个 / {manifest['total_bytes']} 字节；归档 {manifest['archive']['bytes']} 字节")
    print(f"归档 SHA-256 {manifest['archive']['sha256']}")


def verify(directory: Path, strict: bool = False) -> int:
    manifest_path = directory / "manifest.json"
    if not manifest_path.is_file():
        print(f"缺少 manifest.json：{directory}", file=sys.stderr)
        return 2
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    archive = directory / manifest["archive"]["path"]
    actual_archive = sha256(archive)
    problems = 0
    if actual_archive != manifest["archive"]["sha256"]:
        print(f"归档摘要不符：{archive}")
        problems += 1
    expected = {e["path"]: e for e in manifest["files"]}
    current = {p.as_posix(): p for p in iter_files()}
    drift = 0
    for path in sorted(expected):
        if path not in current:
            print(f"工作区缺失（可回退）：{path}")
            drift += 1
            continue
        got = sha256(ROOT / path)
        if got != expected[path]["sha256"]:
            print(f"工作区已变化：{path}")
            drift += 1
    for path in sorted(set(current) - set(expected)):
        print(f"提示：快照后新增文件（不计失败）：{path}")
    if problems:
        print(f"校验失败：{problems} 项归档问题")
        return 1
    print(f"归档完整：{len(expected)} 个文件；工作区相对快照有 {drift} 处变化")
    if strict and drift:
        print("严格模式：工作区与快照不一致")
        return 1
    return 0


def restore(directory: Path, target: Path) -> int:
    manifest_path = directory / "manifest.json"
    if not manifest_path.is_file() or manifest_path.is_symlink():
        print(f"缺少 manifest.json：{directory}", file=sys.stderr)
        return 2
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    archive_name = Path(manifest["archive"]["path"])
    if archive_name.is_absolute() or ".." in archive_name.parts or len(archive_name.parts) != 1:
        print("归档路径不合法，拒绝恢复", file=sys.stderr)
        return 2
    archive = directory / archive_name
    if not archive.is_file() or archive.is_symlink() or sha256(archive) != manifest["archive"]["sha256"]:
        print("归档摘要不符，拒绝恢复", file=sys.stderr)
        return 2
    if target.exists() and (target.is_symlink() or any(target.iterdir())):
        print(f"目标目录非空或为符号链接，拒绝覆盖：{target}", file=sys.stderr)
        return 2
    c_env = {**os.environ, "LC_ALL": "C"}
    verbose = subprocess.run(
        ["tar", "--zstd", "--quoting-style=literal", "-tvf", str(archive)],
        check=True,
        capture_output=True,
        text=True,
        env=c_env,
    ).stdout.splitlines()
    members = subprocess.run(
        ["tar", "--zstd", "--quoting-style=literal", "-tf", str(archive)],
        check=True,
        capture_output=True,
        text=True,
        env=c_env,
    ).stdout.splitlines()
    if len(verbose) != len(members):
        print("归档条目列表不一致，拒绝恢复", file=sys.stderr)
        return 2
    listed_files: set[str] = set()
    for meta, raw_name in zip(verbose, members):
        if not meta or meta[0] not in ("-", "d"):
            print(f"归档包含非普通文件条目（拒绝符号链接/特殊文件）：{meta}", file=sys.stderr)
            return 2
        if not raw_name or raw_name.startswith("/") or "\\" in raw_name:
            print(f"归档包含非法路径：{raw_name}", file=sys.stderr)
            return 2
        rel = Path(raw_name)
        if rel.is_absolute() or ".." in rel.parts:
            print(f"归档包含越界路径：{raw_name}", file=sys.stderr)
            return 2
        if meta[0] == "-":
            listed_files.add(rel.as_posix())
    expected = {entry["path"]: entry["sha256"] for entry in manifest["files"]}
    if listed_files != set(expected):
        print("归档文件集合与 manifest.json 不符，拒绝恢复", file=sys.stderr)
        return 2
    target.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [
            "tar",
            "--zstd",
            "-xf",
            str(archive),
            "-C",
            str(target),
            "--no-same-owner",
            "--no-same-permissions",
        ],
        check=True,
        env=c_env,
    )
    resolved_target = target.resolve()
    for rel_path, expected_sha in sorted(expected.items()):
        restored = target / rel_path
        if restored.is_symlink() or not restored.is_file() or not restored.resolve().is_relative_to(resolved_target):
            print(f"恢复文件位置异常：{rel_path}", file=sys.stderr)
            return 2
        if sha256(restored) != expected_sha:
            print(f"恢复文件摘要不符：{rel_path}", file=sys.stderr)
            return 2
    print(f"已恢复并核验 {len(expected)} 个文件到：{target}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--label", default="manual")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--verify", type=Path)
    parser.add_argument("--strict", action="store_true")
    parser.add_argument("--restore-to", type=Path)
    args = parser.parse_args()
    if args.verify:
        return verify(args.verify.resolve(), args.strict)
    if args.restore_to and args.output:
        return restore(args.output.resolve(), args.restore_to.resolve())
    stamp = datetime.now().strftime("%Y-%m-%d")
    output = args.output or (ROOT / ".tools" / "snapshots" / f"{stamp}-{args.label}")
    create(args.label, output.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
