import glob
import json
import os
import subprocess
import tomllib
from typing import Dict, Iterable, List, Optional, Set, Tuple

LICENCE_PREFIXES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE", "AUTHORS")
Crate = Tuple[str, str]


def locked_crates(workspace: str, roots: Iterable[str]) -> List[Crate]:
    with open(os.path.join(workspace, "Cargo.lock"), "rb") as handle:
        packages = tomllib.load(handle)["package"]
    versions: Dict[str, List[str]] = {}
    for package in packages:
        versions.setdefault(package["name"], []).append(package["version"])
    by_key = {(p["name"], p["version"]): p for p in packages}
    queue = [(p["name"], p["version"]) for p in packages if p["name"] in set(roots) and "source" not in p]
    seen: Set[Crate] = set(queue)
    while queue:
        key = queue.pop()
        for spec in by_key[key].get("dependencies", []):
            dep = _dependency(spec, versions)
            if dep not in seen:
                seen.add(dep)
                queue.append(dep)
    return sorted(crate for crate in seen if "source" in by_key[crate])


def _dependency(spec: str, versions: Dict[str, List[str]]) -> Crate:
    parts = spec.split(" ")
    if len(parts) >= 2:
        return parts[0], parts[1]
    return parts[0], versions[parts[0]][0]


def cargo_metadata(workspace: str, offline: bool) -> Dict[Crate, dict]:
    cargo = os.environ.get("CARGO", "cargo")
    command = [cargo, "metadata", "--format-version", "1", "--locked"] + (["--offline"] if offline else [])
    try:
        done = subprocess.run(command, cwd=workspace, capture_output=True, text=True, check=True, timeout=900)
    except (OSError, subprocess.SubprocessError):
        return {}
    return {(p["name"], p["version"]): p for p in json.loads(done.stdout)["packages"]}


def _registry_manifest(crate: Crate) -> Optional[str]:
    home = os.environ.get("CARGO_HOME", os.path.join(os.path.expanduser("~"), ".cargo"))
    found = glob.glob(os.path.join(home, "registry", "src", "*", f"{crate[0]}-{crate[1]}", "Cargo.toml"))
    return found[0] if found else None


def _from_manifest(path: str) -> dict:
    with open(path, "rb") as handle:
        package = tomllib.load(handle).get("package", {})
    return {"license": package.get("license"), "license_file": package.get("license-file"),
            "repository": package.get("repository"), "manifest_path": path}


def describe(crate: Crate, metadata: Dict[Crate, dict]) -> dict:
    meta = metadata.get(crate)
    if meta is None:
        manifest = _registry_manifest(crate)
        meta = _from_manifest(manifest) if manifest else {}
    folder = os.path.dirname(meta["manifest_path"]) if meta.get("manifest_path") else None
    files = _licence_files(folder, meta.get("license_file")) if folder and os.path.isdir(folder) else []
    return {
        "licence": meta.get("license") or ("see licence file" if meta.get("license_file") else "unknown here"),
        "source": meta.get("repository") or f"https://crates.io/crates/{crate[0]}/{crate[1]}",
        "files": files,
        "state": "files" if files else ("no-files" if folder and os.path.isdir(folder) else "missing"),
    }


def vendored(crate: Crate, root: str) -> Optional[Tuple[List[Tuple[str, str]], str]]:
    """The upstream licence texts kept in root/<name>-<version>/ for a crate whose published package has none.

    Each folder holds the licence files under their upstream names and a SOURCE.txt naming where they came from."""
    folder = os.path.join(root, f"{crate[0]}-{crate[1]}")
    source_path = os.path.join(folder, "SOURCE.txt")
    if not os.path.isfile(source_path):
        return None
    with open(source_path, encoding="utf-8") as handle:
        source = handle.read()
    names = sorted(name for name in os.listdir(folder) if name != "SOURCE.txt" and os.path.isfile(os.path.join(folder, name)))
    if not names:
        return None
    files = []
    for name in names:
        with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as handle:
            files.append((name, handle.read()))
    return files + [("SOURCE.txt", source)], _source_line(source)


def _source_line(source: str) -> str:
    lines = source.splitlines()
    if lines and lines[0].startswith("reconstructed"):
        return ("The published crate carries no licence file and none exists upstream; the text below is "
                f"{lines[0].strip()}, and SOURCE.txt below names the standard text used.")
    fields: Dict[str, str] = {}
    for line in lines:
        if ": " in line and not line.startswith(" "):
            key, value = line.split(": ", 1)
            fields.setdefault(key, value.strip())
    later = " (some files from a later commit)" if source.count("\nRef: ") > 1 else ""
    return (f"The published crate carries no licence file; the texts below are the upstream files from "
            f"{fields.get('Repository', 'its repository')} at {fields.get('Ref', 'the published commit')}{later}, "
            "and SOURCE.txt below names each file.")


def _licence_files(folder: str, named: Optional[str]) -> List[Tuple[str, str]]:
    names = sorted(name for name in os.listdir(folder) if name.upper().startswith(LICENCE_PREFIXES)
                   and os.path.isfile(os.path.join(folder, name)))
    if named and named not in names and os.path.isfile(os.path.join(folder, named)):
        names.append(named)
    files = []
    for name in names:
        with open(os.path.join(folder, name), "r", encoding="utf-8", errors="replace") as handle:
            files.append((name, handle.read()))
    return files
