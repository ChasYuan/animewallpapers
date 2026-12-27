"""从锁文件、已安装包清单及离线 Cargo 元数据记录许可证声明；不自动选择许可。"""
import argparse
import hashlib
import json
import tomllib
from datetime import datetime
from pathlib import Path


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def normalize_metadata_paths(metadata_paths):
    if isinstance(metadata_paths, (Path, str)):
        return [Path(metadata_paths)]
    paths = [Path(path) for path in metadata_paths]
    if not paths:
        raise ValueError("缺少 Cargo 元数据输入")
    return paths


def metadata_cli_args(inputs):
    if "cargo_metadata_files" in inputs:
        return " ".join(f"--cargo-metadata .tools/runtime/{item['filename']}" for item in inputs["cargo_metadata_files"])
    return f"--cargo-metadata .tools/runtime/{inputs['cargo_metadata_filename']}"


def collect(project, metadata_paths):
    paths = normalize_metadata_paths(metadata_paths)
    resolved_packages = {}
    app_license = None
    metadata_files = []
    for index, metadata_path in enumerate(paths):
        metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
        nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
        packages = {package["id"]: package for package in metadata["packages"]}
        root = metadata["resolve"]["root"]
        if root is None or root not in nodes or packages[root]["manifest_path"] != str(project / "backend/Cargo.toml"):
            raise ValueError("元数据不属于当前应用")
        root_license = packages[root].get("license")
        if index == 0:
            app_license = root_license
        elif app_license != root_license:
            raise ValueError("多平台元数据根包声明不一致")
        selected, pending = set(), [root]
        while pending:
            identity = pending.pop()
            if identity in selected:
                continue
            selected.add(identity)
            pending.extend(dependency["pkg"] for dependency in nodes[identity]["deps"])
        for identity in selected - {root}:
            package = packages[identity]
            existing = resolved_packages.get(identity)
            if existing is not None:
                if (existing["name"], existing["version"], existing.get("license"), existing["manifest_path"], existing.get("license_file"), existing.get("source")) != (package["name"], package["version"], package.get("license"), package["manifest_path"], package.get("license_file"), package.get("source")):
                    raise ValueError("多平台元数据同包信息不一致")
            else:
                resolved_packages[identity] = package
        metadata_files.append({"filename": metadata_path.name, "sha256": digest(metadata_path)})
    rust = []
    for package in resolved_packages.values():
        manifest = Path(package["manifest_path"])
        # 只有存在实际包清单才记录为本地证据，避免把锁文件包名当已核验许可。
        if not manifest.is_file():
            raise ValueError("依赖清单缺失；不生成完整性声明")
        actual = tomllib.loads(manifest.read_text(encoding="utf-8"))["package"]
        if package.get('source') is None:
            raise ValueError('local_dependency_requires_review')
        if actual.get("name") != package["name"] or actual.get("version") != package["version"] or actual.get("license") != package.get("license"):
            raise ValueError("离线元数据与依赖清单已不一致")
        license_file = Path(package["license_file"]) if package.get("license_file") else None
        rust.append({"name": package["name"], "version": package["version"], "declared_license": package.get("license"), "license_file_present": license_file.is_file() if license_file else False, "license_file_sha256": digest(license_file) if license_file and license_file.is_file() else None, "manifest_sha256": digest(manifest)})
    rust.sort(key=lambda package: (package["name"], package["version"]))
    lock_path = project / "package-lock.json"
    lock = json.loads(lock_path.read_text(encoding="utf-8"))
    node = []
    for relative, entry in lock["packages"].items():
        if not relative:
            continue
        # 输入来自项目锁，不允许把任意外部路径纳入扫描。
        if not relative.startswith("node_modules/") or ".." in Path(relative).parts:
            raise ValueError("不支持的依赖路径")
        manifest_path = project / relative / "package.json"
        manifest = json.loads(manifest_path.read_text(encoding="utf-8")) if manifest_path.is_file() else None
        if manifest and manifest.get("version") != entry["version"]:
            raise ValueError("已安装包版本与锁文件不一致")
        declared = manifest.get("license") if manifest else entry.get("license")
        node.append({"name": manifest.get("name", relative.split("node_modules/")[-1]) if manifest else relative.split("node_modules/")[-1], "version": entry["version"], "declared_license": declared, "evidence": "installed-package-manifest" if manifest else "lock-only", "manifest_sha256": digest(manifest_path) if manifest else None, "dev": entry.get("dev", False), "optional": entry.get("optional", False)})
    node.sort(key=lambda package: (package["name"], package["version"], package["evidence"]))
    multi_target = len(metadata_files) > 1
    inputs = {"cargo_lock_sha256": digest(project / "backend/Cargo.lock"), "package_lock_sha256": digest(lock_path)}
    if multi_target:
        inputs["cargo_metadata_files"] = metadata_files
        scope = {"cargo": "x86_64-unknown-linux-gnu and x86_64-pc-windows-msvc all-features resolved dependency union including build/test dependencies", "npm": "all lock entries; installed manifests and uninstalled optional packages distinguished", "exclusions": ["system GTK/NSS/graphics/Secret Service and Windows OS libraries", "non-Linux/Windows target Rust dependencies", "complete license texts and notices", "distribution license selection and legal review"]}
    else:
        inputs["cargo_metadata_sha256"] = metadata_files[0]["sha256"]
        inputs["cargo_metadata_filename"] = metadata_files[0]["filename"]
        scope = {"cargo": "x86_64-unknown-linux-gnu all-features resolved dependency closure including build/test dependencies", "npm": "all lock entries; installed manifests and uninstalled optional packages distinguished", "exclusions": ["system GTK/NSS/graphics/Secret Service libraries", "other-target Rust dependencies", "complete license texts and notices", "distribution license selection and legal review"]}
    return {"schema_version": 1, "generated_on": datetime.now().astimezone().date().isoformat(), "scope": scope, "inputs": inputs, "application_declared_license": app_license, "cargo": rust, "npm": node}


def render(report):
    multi_target = "cargo_metadata_files" in report["inputs"]
    rust_scope = "Linux x86_64与Windows x86_64、全部特性的已解析依赖并集（含构建／测试依赖）" if multi_target else "Linux x86_64、全部特性的已解析依赖闭包（含构建／测试依赖）"
    exclusions = "不包含系统GTK／NSS／图形驱动／Secret Service与Windows系统运行库、其他非目标平台Rust增量、完整许可全文与声明、发行许可选择或法律审视。" if multi_target else "不包含系统GTK／NSS／图形驱动／Secret Service、其他目标Rust增量、完整许可全文与声明、发行许可选择或法律审视。"
    rows = ["# 依赖许可证声明清单", "", f"证据日期：{report['generated_on']}。原始结构化记录见 [dependency-licenses.json](dependency-licenses.json)。", "", f"Rust范围为{rust_scope}；npm列出锁文件全部条目，区分已安装包清单与仅锁文件声明。按原文记录，未替项目选择双重许可，不表示所有依赖都会进入运行产物。", "", f"{exclusions}应用Cargo清单当前未声明许可证；图标ISC只覆盖图标。完整发行审视仍待完成。", "", f"复现：先按 [开发指南](DEVELOPMENT.md#许可材料与依赖核对) 生成离线元数据，再执行 `python3 scripts/collect_licenses.py {metadata_cli_args(report['inputs'])}`；输入锁摘要和包清单摘要保留。", ""]
    for key, title in (("cargo", "Rust"), ("npm", "npm")):
        rows += [f"## {title}（{len(report[key])}条）", "", "| 包 | 版本 | 原声明 | 证据 |", "| --- | --- | --- | --- |"]
        for package in report[key]:
            evidence = package.get("evidence", "本地包清单")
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


def check_archived(project, report):
    json_path = project / "docs/dependency-licenses.json"
    md_path = project / "docs/DEPENDENCY_LICENSES.md"
    if any(p.is_symlink() or not p.is_file() for p in (json_path, md_path)):
        raise ValueError("archived_license_inventory_missing")
    existing = json.loads(json_path.read_text(encoding="utf-8"))
    comparable = lambda item: {
        "schema_version": item.get("schema_version"),
        "scope": item.get("scope"),
        "cargo_lock_sha256": item.get("inputs", {}).get("cargo_lock_sha256"),
        "package_lock_sha256": item.get("inputs", {}).get("package_lock_sha256"),
        "application_declared_license": item.get("application_declared_license"),
        "cargo": item.get("cargo"),
        "npm": item.get("npm"),
    }
    if comparable(existing) != comparable(report) or md_path.read_text(encoding="utf-8") != render(existing):
        raise ValueError("archived_license_inventory_changed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo-metadata", type=Path, action="append", required=True)
    parser.add_argument("--check", action="store_true", help="仅核对锁文件、包清单与已归档依赖清单一致，不写入文件")
    args = parser.parse_args()
    project = Path(__file__).resolve().parent.parent
    report = collect(project, args.cargo_metadata)
    if args.check:
        check_archived(project, report)
    else:
        (project / "docs/dependency-licenses.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
        (project / "docs/DEPENDENCY_LICENSES.md").write_text(render(report), encoding="utf-8", newline="\n")
    print(json.dumps({"cargo": len(report["cargo"]), "npm": len(report["npm"]), "missing_declarations": sum(not package["declared_license"] and not package.get("license_file_present", False) for key in ("cargo", "npm") for package in report[key]), "npm_lock_only": sum(package["evidence"] == "lock-only" for package in report["npm"]), "check_only": args.check}, ensure_ascii=False))
