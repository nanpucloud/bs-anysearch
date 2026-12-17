#!/usr/bin/env python3
"""检查 dist 归档一致性：版本、manifest、二进制 --version、SHA256SUMS。

用法：
    python3 scripts/check_release.py

退出码：0=一致；1=不一致。签名占位符只告警，不阻止未签名归档检查。
"""

from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"


def cargo_version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'^version = "([^"]+)"', text, re.MULTILINE)
    if not match:
        raise SystemExit("Cargo.toml 缺 version")
    return match.group(1)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    version = cargo_version()
    name = f"bs-anysearch-source-{version}"
    archive = DIST / f"{name}.zip"
    problems: list[str] = []

    manifest = json.loads((ROOT / "manifest.proposed.json").read_text(encoding="utf-8"))
    if manifest.get("version") != version:
        problems.append(f"manifest 版本 {manifest.get('version')} != Cargo {version}")

    if not archive.is_file():
        print(f"不一致：缺归档 {archive}", file=sys.stderr)
        return 1

    with zipfile.ZipFile(archive) as handle:
        names = set(handle.namelist())
        for required in ("manifest.json", "config.schema.json", "bin/bs-anysearch-engine"):
            if required not in names:
                problems.append(f"归档缺 {required}")
        inner = json.loads(handle.read("manifest.json"))
        if inner.get("version") != version:
            problems.append(f"归档 manifest 版本 {inner.get('version')} != {version}")
        if str(inner.get("public_key", "")).startswith("<待确认"):
            print("警告：归档 manifest 仍是未签名占位符", file=sys.stderr)

    sums = DIST / "SHA256SUMS"
    if not sums.is_file():
        problems.append("缺 SHA256SUMS")
    else:
        line = next(
            (
                item
                for item in sums.read_text(encoding="utf-8").splitlines()
                if item.endswith(f"  {name}.zip")
            ),
            "",
        )
        if not line:
            problems.append("SHA256SUMS 缺当前归档")
        elif line.split()[0] != sha256(archive):
            problems.append("SHA256SUMS 与归档不一致")

    with tempfile.TemporaryDirectory() as tmp:
        with zipfile.ZipFile(archive) as handle:
            handle.extract("bin/bs-anysearch-engine", tmp)
        binary = Path(tmp) / "bin/bs-anysearch-engine"
        binary.chmod(0o755)
        result = subprocess.run([str(binary), "--version"], capture_output=True, text=True)
        if result.returncode != 0 or version not in result.stdout:
            problems.append(
                f"二进制 --version 不匹配：{result.stdout.strip()} {result.stderr.strip()}"
            )

    if problems:
        for item in problems:
            print(f"不一致：{item}", file=sys.stderr)
        return 1
    print(f"归档一致：{archive.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
