"""只读采集 M0 平台基准；不联网、不安装工具、不改变显示模式。"""

import argparse
import json
import os
import platform
import re
import shutil
import subprocess
from datetime import datetime, timezone
from pathlib import Path


def probe(args):
    if shutil.which(args[0]) is None:
        return {"status": "missing", "command": args}
    try:
        result = subprocess.run(
            args, capture_output=True, text=True, timeout=10, check=False
        )
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "command": args}
    except OSError:
        return {"status": "unavailable", "command": args}
    # 不记录 stderr；其中可能包含本地用户路径。去掉颜色和显示设备 UUID。
    output = re.sub(r"\x1b\[[0-9;]*m", "", result.stdout)
    output = re.sub(
        r"\b[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\b",
        "[device-id]",
        output,
    )
    return {
        "status": "ok" if result.returncode == 0 else "failed",
        "command": args,
        "exit_code": result.returncode,
        "stdout": output.strip(),
    }


def collect(include_display=False):
    system = platform.system()
    commands = {
        "node": ["node", "--version"],
        "npm": ["npm", "--version"],
        "rustc": ["rustc", "--version"],
        "cargo": ["cargo", "--version"],
        "cc": ["cc", "--version"],
    }
    report = {
        "schema_version": 1,
        "captured_at_utc": datetime.now(timezone.utc).isoformat(),
        "system": system,
        "architecture": platform.machine(),
        "kernel": platform.release(),
        "session": {
            name: os.environ.get(name)
            for name in ("XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE")
        },
    }
    if system == "Linux":
        release = Path("/etc/os-release")
        report["os_release"] = release.read_text() if release.exists() else None
        commands.update(
            {
                "flatpak": ["flatpak", "--version"],
                "flatpak_builder": ["flatpak-builder", "--version"],
                "flatpak_runtimes": [
                    "flatpak", "list", "--runtime", "--columns=application,branch,arch"
                ],
                "graphics": ["lspci", "-nnk", "-d", "::03xx"],
                "native_libraries": [
                    "pkg-config", "--modversion", "gtk+-3.0", "webkit2gtk-4.1",
                    "javascriptcoregtk-4.1", "libsoup-3.0", "openssl", "librsvg-2.0"
                ],
            }
        )
        desktop = report["session"]["XDG_CURRENT_DESKTOP"] or ""
        if include_display and "KDE" in desktop.split(":"):
            commands["display"] = ["kscreen-doctor", "-o"]
        else:
            report["display"] = {
                "status": "not_collected",
                "reason": "KDE 使用 --display；GNOME 需另附实际显示模式记录",
            }
    elif system == "Darwin":
        commands.update(
            {
                "os_version": ["sw_vers", "-productVersion"],
                "xcode": ["xcodebuild", "-version"],
                "sdk": ["xcrun", "--show-sdk-version"],
            }
        )
        report["display"] = {
            "status": "not_collected", "reason": "需另附实际显示模式和刷新率记录"
        }
    report["probes"] = {name: probe(args) for name, args in commands.items()}
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--display", action="store_true", help="只读采集 KDE 显示模式")
    options = parser.parse_args()
    print(json.dumps(collect(options.display), ensure_ascii=False, indent=2))
