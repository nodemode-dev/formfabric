import json
import re
import shutil
import subprocess
import sys
import tomllib

from conftest import REPO

COPIED = ("setup/notices.py", "setup/notices_crates.py", "backend/requirements.txt", "frontend/package-lock.json",
          "src-tauri/Cargo.lock", "native/Cargo.lock", "THIRD-PARTY-NOTICES.txt")
RULE = "=" * 78


def section(text: str, header: str) -> str:
    start = text.index(f"{RULE}\n{header}\n")
    end = text.index(f"\n{RULE}\n", start + 1)
    return text[start:end]


def notices_copy(tmp_path):
    for rel in COPIED:
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO / rel, tmp_path / rel)
    return tmp_path


def run_check(root):
    return subprocess.run([sys.executable, str(root / "setup" / "notices.py"), "--check"], capture_output=True, text=True, timeout=120)


def test_the_window_is_served_the_licence_text_of_every_shipped_package_and_pin(client):
    res = client.get("/api/notices")
    assert res.status_code == 200 and res.headers["content-type"].startswith("text/plain")
    text = res.text
    lock = json.loads((REPO / "frontend" / "package-lock.json").read_text(encoding="utf-8"))["packages"]
    shipped_npm = json.loads((REPO / "frontend" / "package.json").read_text(encoding="utf-8"))["dependencies"]
    pins = re.findall(r"^([A-Za-z0-9._-]+)(?:\[[^\]]*\])?==([^\s;]+)", (REPO / "backend" / "requirements.txt").read_text(encoding="utf-8"), re.M)
    headers = [f"npm: {name} {lock[f'node_modules/{name}']['version']}" for name in shipped_npm]
    headers += [f"python: {name.lower()} {version}" for name, version in pins if name != "maturin"]
    crates = tomllib.loads((REPO / "src-tauri" / "Cargo.lock").read_text(encoding="utf-8"))["package"]
    headers += ["crate: tauri " + next(p["version"] for p in crates if p["name"] == "tauri")]
    for header in headers:
        body = section(text, header)
        assert "[[ begin file " in body or "shared text T" in body or "Note: " in body, header
    assert "Python Software Foundation" in text and "Permission is hereby granted, free of charge" in text


def test_a_build_without_the_notices_file_says_so_instead_of_inventing_one(client, monkeypatch, tmp_path):
    from app.core import config

    monkeypatch.setattr(config, "notices_path", lambda: tmp_path / "none.txt")
    res = client.get("/api/notices")
    assert res.status_code == 404 and "THIRD-PARTY-NOTICES.txt" in res.json()["error"]


def test_the_notices_check_passes_on_this_tree():
    done = run_check(REPO)
    assert (done.returncode, done.stdout.strip()) == (0, "third-party notices cover everything that ships")


def test_the_notices_check_names_a_crate_that_ships_without_a_notice_and_one_that_no_longer_ships(tmp_path):
    root = notices_copy(tmp_path)
    target = root / "THIRD-PARTY-NOTICES.txt"
    text = target.read_text(encoding="utf-8")
    zip_section = section(text, "crate: zip 9.2.0")
    text = text.replace(zip_section, zip_section.replace("crate: zip 9.2.0", "crate: zip 1.0.0"))
    target.write_text(text, encoding="utf-8")
    done = run_check(root)
    assert done.returncode == 1
    assert done.stdout.splitlines() == ["crate zip 9.2.0 ships but has no notice", "crate zip 1.0.0 has a notice but no longer ships"]


def test_the_notices_check_names_a_pin_the_notices_do_not_match(tmp_path):
    root = notices_copy(tmp_path)
    requirements = root / "backend" / "requirements.txt"
    requirements.write_text(requirements.read_text(encoding="utf-8").replace("fastapi==0.141.1", "fastapi==0.999.0"), encoding="utf-8")
    done = run_check(root)
    assert done.returncode == 1
    assert "python fastapi 0.999.0 is pinned but the notices list 0.141.1" in done.stdout.splitlines()


def test_the_notices_check_refuses_a_section_with_neither_licence_text_nor_a_note(tmp_path):
    root = notices_copy(tmp_path)
    target = root / "THIRD-PARTY-NOTICES.txt"
    text = target.read_text(encoding="utf-8")
    zip_section = section(text, "crate: zip 9.2.0")
    target.write_text(text.replace(zip_section, "\n".join(zip_section.split("\n")[:4])), encoding="utf-8")
    done = run_check(root)
    assert done.returncode == 1 and done.stdout.splitlines() == ["crate zip 9.2.0 has no licence text or note"]


def test_a_crate_published_without_a_licence_file_carries_the_upstream_text_and_names_its_source():
    text = (REPO / "THIRD-PARTY-NOTICES.txt").read_text(encoding="utf-8")
    body = section(text, "crate: alloc-stdlib 0.3.0")
    assert "upstream files from https://github.com/dropbox/rust-alloc-no-stdlib at 0a81fd6928ea3b33c8cd484aa4575d50ffb98012" in body
    assert "[[ begin file SOURCE.txt ]]" in body and ("[[ begin file LICENSE ]]" in body or "[[ file LICENSE: shared text T" in body)
    reconstructed = section(text, "crate: selectors 0.38.0")
    assert "none exists upstream; the text below is reconstructed from SPDX MPL-2.0" in reconstructed
    assert "its SPDX licence and repository are given above" not in text


def test_every_kept_licence_text_folder_has_its_source_and_a_licence_file():
    for folder in sorted((REPO / "setup" / "licence_texts" / "crate").iterdir()):
        names = {path.name for path in folder.iterdir()}
        assert "SOURCE.txt" in names and len(names) > 1, folder.name


def test_the_notices_check_names_kept_licence_texts_the_notices_drop_or_no_crate_ships(tmp_path):
    root = notices_copy(tmp_path)
    kept = root / "setup" / "licence_texts" / "crate"
    shutil.copytree(REPO / "setup" / "licence_texts" / "crate" / "alloc-stdlib-0.3.0", kept / "alloc-stdlib-0.3.0")
    shutil.copytree(REPO / "setup" / "licence_texts" / "crate" / "alloc-stdlib-0.3.0", kept / "alloc-stdlib-0.1.0")
    target = root / "THIRD-PARTY-NOTICES.txt"
    text = target.read_text(encoding="utf-8")
    old = section(text, "crate: alloc-stdlib 0.3.0")
    bare = "\n".join(old.split("\n")[:4] + ["Note: The published crate carries no licence file; its SPDX licence and repository are given above."])
    target.write_text(text.replace(old, bare), encoding="utf-8")
    done = run_check(root)
    assert done.returncode == 1
    assert done.stdout.splitlines() == [
        "setup/licence_texts/crate/alloc-stdlib-0.1.0 is kept for a crate that does not ship",
        "crate alloc-stdlib 0.3.0 has licence texts in setup/licence_texts/crate/alloc-stdlib-0.3.0 but its notice does not carry them",
    ]
