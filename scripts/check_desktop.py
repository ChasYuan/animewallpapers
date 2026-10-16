"""只读检查 Linux 桌面锁屏，避免把 hidden 冒烟结果误判为应用渲染失败。"""
import json
import subprocess


def desktop_state():
    try:
        result = subprocess.run(
            ["qdbus6", "org.freedesktop.ScreenSaver", "/ScreenSaver",
             "org.freedesktop.ScreenSaver.GetActive"],
            capture_output=True, text=True, timeout=5, check=False,
        )
    except (OSError, subprocess.TimeoutExpired):
        return {"state": "unknown", "reason": "session_unavailable"}
    if result.returncode != 0:
        return {"state": "unknown", "reason": "session_unavailable"}
    value = result.stdout.strip()
    if value == "true":
        return {"state": "locked", "reason": "visible_validation_blocked"}
    if value == "false":
        return {"state": "unlocked", "reason": "visibility_still_requires_validation"}
    return {"state": "unknown", "reason": "unexpected_response"}


def require_unlocked_desktop():
    state = desktop_state()
    if state["state"] != "unlocked":
        raise RuntimeError("可见桌面验证未启动：" + state["state"] + "；不修改锁屏状态")
    return state


if __name__ == "__main__":
    state = desktop_state()
    print(json.dumps(state, ensure_ascii=False))
    raise SystemExit({"unlocked": 0, "locked": 2, "unknown": 3}[state["state"]])
