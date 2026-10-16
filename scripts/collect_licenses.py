"""从锁文件、已安装包清单及离线 Cargo 元数据记录许可证声明；不自动选择许可。"""
import argparse
import hashlib
import json
import tomllib
from datetime import datetime
from pathlib import Path
from verify_vendor import verified_package


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def collect(project, metadata_path):
    metadata = json.loads(metadata_path.read_text())
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    packages = {package["id"]: package for package in metadata["packages"]}
    root = metadata["resolve"]["root"]
    if root is None or root not in nodes or packages[root]["manifest_path"] != str(project / "src-tauri/Cargo.toml"):
        raise ValueError("元数据不属于当前应用")
    selected, pending = set(), [root]
    while pending:
        identity = pending.pop()
        if identity in selected:
            continue
        selected.add(identity)
        pending.extend(dependency["pkg"] for dependency in nodes[identity]["deps"])
    rust = []
    for identity in selected - {root}:
        package = packages[identity]
        manifest = Path(package["manifest_path"])
        # 只有存在实际包清单才记录为本地证据，避免把锁文件包名当已核验许可。
        if not manifest.is_file():
            raise ValueError("依赖清单缺失；不生成完整性声明")
        actual = tomllib.loads(manifest.read_text())["package"]
        vendor = verified_package(project, package) if package.get('source') is None else None
        if actual.get("name") != package["name"] or actual.get("version") != package["version"] or actual.get("license") != package.get("license"):
            raise ValueError("离线元数据与依赖清单已不一致")
        license_file = Path(package["license_file"]) if package.get("license_file") else None
        rust.append({"name": package["name"], "version": package["version"], "declared_license": package.get("license"), "license_file_present": license_file.is_file() if license_file else False, "license_file_sha256": digest(license_file) if license_file and license_file.is_file() else None, "manifest_sha256": digest(manifest), **({'local_patch': vendor} if vendor else {})})
    rust.sort(key=lambda package: (package["name"], package["version"]))
    lock_path = project / "package-lock.json"
    lock = json.loads(lock_path.read_text())
    node = []
    for relative, entry in lock["packages"].items():
        if not relative:
            continue
        # 输入来自项目锁，不允许把任意外部路径纳入扫描。
        if not relative.startswith("node_modules/") or ".." in Path(relative).parts:
            raise ValueError("不支持的依赖路径")
        manifest_path = project / relative / "package.json"
        manifest = json.loads(manifest_path.read_text()) if manifest_path.is_file() else None
        if manifest and manifest.get("version") != entry["version"]:
            raise ValueError("已安装包版本与锁文件不一致")
        declared = manifest.get("license") if manifest else entry.get("license")
        node.append({"name": manifest.get("name", relative.split("node_modules/")[-1]) if manifest else relative.split("node_modules/")[-1], "version": entry["version"], "declared_license": declared, "evidence": "installed-package-manifest" if manifest else "lock-only", "manifest_sha256": digest(manifest_path) if manifest else None, "dev": entry.get("dev", False), "optional": entry.get("optional", False)})
    node.sort(key=lambda package: (package["name"], package["version"], package["evidence"]))
    return {"schema_version": 1, "generated_on": datetime.now().astimezone().date().isoformat(), "scope": {"cargo": "x86_64-unknown-linux-gnu all-features resolved dependency closure including build/test dependencies", "npm": "all lock entries; installed manifests and uninstalled optional packages distinguished", "exclusions": ["system WebKitGTK/GTK/graphics libraries", "other-target Rust dependencies", "complete license texts and notices", "distribution license selection and legal review"]}, "inputs": {"cargo_lock_sha256": digest(project / "src-tauri/Cargo.lock"), "package_lock_sha256": digest(lock_path), "cargo_metadata_sha256": digest(metadata_path), "cargo_metadata_filename":metadata_path.name}, "application_declared_license": packages[root].get("license"), "cargo": rust, "npm": node}


def render(report):
    rows = ["# 依赖许可证声明清单", "", f"证据日期：{report['generated_on']}。原始结构化记录见 [dependency-licenses.json](dependency-licenses.json)。", "", "Rust范围为Linux x86_64、全部特性的已解析依赖闭包（含构建／测试依赖）；npm列出锁文件全部条目，区分已安装包清单与仅锁文件声明。按原文记录，未替项目选择双重许可，不表示所有依赖都会进入运行产物。", "", "不包含系统WebKitGTK／GTK／驱动、其他目标Rust增量、完整许可全文与声明、发行许可选择或法律审视。应用Cargo清单当前未声明许可证；图标ISC只覆盖图标。完整发行审视仍待完成。", "", f"复现：先运行README中的离线元数据命令，再执行 `python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/{report['inputs']['cargo_metadata_filename']}`；输入锁摘要和包清单摘要保留。", ""]
    for key, title in (("cargo", "Rust"), ("npm", "npm")):
        rows += [f"## {title}（{len(report[key])}条）", "", "| 包 | 版本 | 原声明 | 证据 |", "| --- | --- | --- | --- |"]
        for package in report[key]:
            evidence = package.get("evidence", "本地包清单")
            if package.get('local_patch'):
                evidence += "／项目内上游安全回移（来源已核对）"
            if package.get("license_file_present"):
                evidence += "／license_file摘要"
            declaration = package["declared_license"] or "未提供"
            if not isinstance(declaration, str):
                declaration = json.dumps(declaration, ensure_ascii=False)
            cells = [package["name"], package["version"], declaration, evidence]
            rows.append("| " + " | ".join(str(cell).replace("|", "\\|").replace("\n", " ") for cell in cells) + " |")
        rows.append("")
    rows += ['许可与声明原文另见[归档范围与缺项](DEPENDENCY_LICENSE_TEXTS.md)、[按包机器索引](dependency-license-texts.json)及[原文合集](THIRD_PARTY_LICENSE_TEXTS.txt)。本声明清单的排除项不替代独立原文归档范围。', '']
    return "\n".join(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo-metadata", type=Path, required=True)
    args = parser.parse_args()
    project = Path(__file__).resolve().parent.parent
    report = collect(project, args.cargo_metadata)
    (project / "docs/dependency-licenses.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    (project / "docs/DEPENDENCY_LICENSES.md").write_text(render(report))
    print(json.dumps({"cargo": len(report["cargo"]), "npm": len(report["npm"]), "missing_declarations": sum(not package["declared_license"] and not package.get("license_file_present", False) for key in ("cargo", "npm") for package in report[key]), "npm_lock_only": sum(package["evidence"] == "lock-only" for package in report["npm"])}, ensure_ascii=False))
