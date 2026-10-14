"""只读核验 yande.re 热门；不使用凭据、不跟随重定向，只保存白名单公开字段。"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import subprocess
from urllib.parse import urlencode

FIELDS = ("id", "width", "height", "author", "score", "rating", "tags",
          "preview_url", "created_at")


def probe(case):
    name, route, params = case
    url = "https://yande.re/post/" + route + ".json?" + urlencode(params)
    response = subprocess.run([
        "curl", "--silent", "--show-error", "--connect-timeout", "8", "--max-time", "20",
        "--max-filesize", "2097152", "--write-out", "\n%{http_code} %{content_type}", url,
    ], capture_output=True, timeout=25)
    receipt = {"name": name, "url": url, "curl_exit": response.returncode}
    if response.returncode:
        return receipt, None
    body, _, status = response.stdout.rpartition(b"\n")
    receipt["status"] = status.decode()
    receipt["body_sha256"] = hashlib.sha256(body).hexdigest()
    try:
        posts = json.loads(body)
        if not isinstance(posts, list):
            receipt["shape"] = type(posts).__name__
            return receipt, None
        sample = [{key: item[key] for key in FIELDS if key in item} for item in posts]
        receipt.update(count=len(posts), ids=[p["id"] for p in sample],
                       ratings=sorted({p["rating"] for p in sample}),
                       score_desc=all(a["score"] >= b["score"] for a, b in zip(sample, sample[1:])),
                       created_at=[p.get("created_at") for p in sample])
        return receipt, sample
    except (ValueError, TypeError, KeyError):
        receipt["shape"] = "unexpected"
        return receipt, None


def run(output):
    output.mkdir(parents=True, exist_ok=False)
    cases = []
    for name, route, params in [
        ("recent", "popular_recent", {"period": "1d"}),
        ("day", "popular_by_day", {"year": 2026, "month": 10, "day": 10}),
        ("week", "popular_by_week", {"year": 2026, "month": 10, "day": 10}),
        ("month", "popular_by_month", {"year": 2026, "month": 10, "day": 10}),
    ]:
        for suffix, extra in [("", {}), ("-safe", {"tags": "rating:safe"}),
                              ("-empty-tag", {"tags": "animewallpaper_contract_nonexistent_20261012"}),
                              ("-page2", {"page": 2, "limit": 3})]:
            cases.append((name + suffix, route, params | extra))
    cases.extend([
        ("day-empty", "popular_by_day", {"year": 1970, "month": 1, "day": 1}),
        ("week-same", "popular_by_week", {"year": 2026, "month": 10, "day": 11}),
        ("month-same", "popular_by_month", {"year": 2026, "month": 10, "day": 20}),
        ("day-invalid", "popular_by_day", {"year": 2026, "month": 13, "day": 1}),
    ])
    results = []
    with ThreadPoolExecutor(max_workers=3) as pool:
        for receipt, sample in pool.map(probe, cases):
            results.append(receipt)
            if sample is not None:
                (output / (receipt["name"] + ".json")).write_text(json.dumps(sample, ensure_ascii=False, indent=2) + "\n")
    report = {"checked_at": datetime.now(timezone.utc).isoformat(), "method": "anonymous GET, no redirects, 3 workers, 20s timeout, 2MiB limit", "cases": results}
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps([{k: v for k, v in r.items() if k not in ("ids", "created_at", "body_sha256")} for r in results], ensure_ascii=False, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True, help="全新批次目录，不覆盖已有记录")
    run(parser.parse_args().output)
