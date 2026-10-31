"""独立KDE WebView冷热缓存与硬链接索引降级；仅操作本次新建的XDG目录。"""
import argparse
import hashlib
import json
import mmap
from pathlib import Path
import shutil

from measure_preview_cache import run as normal_cache, run_phase


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def files(root):
    result = {}
    for path in root.iterdir():
        if path.is_symlink() or not path.is_file():
            raise RuntimeError("测试缓存含非普通文件")
        result[path.name] = digest(path)
    return result


def valid_fallback(phase, before, after, linked):
    return (phase.get("passed") is True and before == after and bool(before)
            and linked is True)


def supported_artifact(binary):
    if binary.stat().st_size == 0:
        return False
    with binary.open("rb") as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as contents:
        # 优化器会折叠warm比较字符串；使用实际保留的冷读入口与独立smoke协议标记。
        return all(contents.find(marker) >= 0 for marker in [b"preview-cache-cold", b"ANIMEWALLPAPER_MEASUREMENT_PREFLIGHT_V1"])


def run(binary, output):
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    report = {"passed": False, "scope": "real JPEG normal cold/warm plus linked-index network fallback; no performance budget"}
    sources = [Path(__file__), Path("scripts/measure_preview_cache.py"), Path("scripts/check_desktop.py"),
               Path("src-tauri/src/resources/disk.rs"), Path("src-tauri/src/downloads.rs"),
               Path("src-tauri/src/storage/startup.rs"), Path("src-tauri/src/storage.rs"),
               Path("src-tauri/src/downloads/directory.rs"), Path("src-tauri/src/lib.rs")]
    frozen = {str(path): digest(path) for path in sources}
    report["source_sha256"] = frozen
    try:
        if not supported_artifact(binary):
            raise RuntimeError("unsupported-artifact")
        report["binary_sha256"] = digest(binary)
        if normal_cache(binary, output / "normal") != 0:
            raise RuntimeError("normal-cache-failed")
        normal = json.loads((output / "normal/report.json").read_text())
        report["normal"] = normal
        fallback = output / "linked-index"
        fallback.mkdir()
        for name in ["data", "cache", "config"]:
            shutil.copytree(output / "normal" / name, fallback / name)
        root = fallback / "cache/io.github.ChasYuan.animewallpaper/previews-v1"
        index = root / "index.sqlite3"
        alias = fallback / "protected-index.sqlite3"
        alias.hardlink_to(index)
        before = files(root)
        alias_before = digest(alias)
        linked = index.samefile(alias) and index.stat().st_nlink == 2
        # 复用cold断言：两次网络正文＋两次内存命中；磁盘索引不可用不是空图片。
        phase = run_phase(output / "normal/anime-wallpaper-smoke", fallback, "fallback")
        after = files(root)
        unchanged = alias_before == digest(alias)
        report["fallback"] = {"phase": phase, "shared_inode_and_two_links": linked,
                              "cache_files_unchanged": before == after,
                              "protected_index_unchanged": unchanged,
                              "index_sha256": alias_before, "cache_file_count": len(before)}
        report["sources_unchanged"] = all(digest(Path(path)) == expected for path, expected in frozen.items())
        report["binary_unchanged"] = digest(output / "normal/anime-wallpaper-smoke") == normal["binary_sha256"] == report["binary_sha256"]
        report["passed"] = valid_fallback(phase, before, after, linked) and unchanged and report["sources_unchanged"] and report["binary_unchanged"]
    except (OSError, RuntimeError, ValueError) as error:
        # 只保留固定异常类型；路径／远端响应不进入公开汇总。
        report["error_type"] = type(error).__name__
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path(".tools/target/release/anime-wallpaper"))
    parser.add_argument("--output", type=Path, required=True)
    arguments = parser.parse_args()
    raise SystemExit(run(arguments.binary, arguments.output))
