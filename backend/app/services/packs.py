import hashlib
import json
import os
import shutil
import tarfile
import tempfile
import threading
import urllib.request
from pathlib import Path

from app.core import config

ENV = "FFB_PACKS_DIR"
STAMP = ".form3d-sha256"
PACKS = {
    "bodies": {"record": "form3d-bodies.json", "command": "body.pack", "archive_env": "FORM3D_BODIES_ARCHIVE", "title": "form3d body pack"},
    "motion": {"record": "form3d-motion.json", "command": "motion.pack", "archive_env": "FORM3D_MOTION_ARCHIVE", "title": "form3d motion pack"},
    "basemeshes": {"record": "form3d-basemeshes.json", "command": "body.pack", "args": {"pack": "basemeshes"}, "archive_env": "FORM3D_BASEMESHES_ARCHIVE", "title": "Blender base meshes"},
    "groom": {"record": "form3d-groom.json", "command": "body.pack", "args": {"pack": "groom"}, "archive_env": "FORM3D_GROOM_ARCHIVE", "title": "form3d hair pack"},
    "poses": {"record": "form3d-poses.json", "command": "body.pack", "args": {"pack": "poses"}, "archive_env": "FORM3D_POSES_ARCHIVE", "title": "form3d pose library"},
}
_lock = threading.Lock()
_jobs: dict = {name: {"state": "idle", "done": 0, "total": 0, "error": None} for name in PACKS}


def folder() -> Path:
    path = config.data_dir() / "packs"
    path.mkdir(parents=True, exist_ok=True)
    return path


def ensure_env() -> None:
    os.environ[ENV] = str(folder())


def _known(name: str) -> dict:
    spec = PACKS.get(name)
    if spec is None:
        raise ValueError(f"there is no pack named {name}; the packs are {', '.join(PACKS)}")
    return spec


def record(name: str) -> dict:
    spec = _known(name)
    try:
        from app.services import engine

        if engine.available():
            reply = engine.dispatch(spec["command"], spec.get("args", {}), notify=False)
            if reply.get("ok"):
                r = reply["result"]
                return {k: r[k] for k in ("version", "tag", "asset", "url", "sha256", "bytes")}
    except ImportError:
        pass
    with (config.REPO / "native" / spec["record"]).open(encoding="utf-8") as handle:
        return json.load(handle)


def _top(rec: dict, name: str) -> str:
    return f"form3d-{name}-{rec['version']}"


def target(name: str, rec: dict) -> Path:
    return folder() / _top(rec, name)


def installed(name: str, rec: dict) -> bool:
    try:
        return (target(name, rec) / STAMP).read_text(encoding="utf-8").strip() == rec["sha256"]
    except OSError:
        return False


def status() -> dict:
    out = []
    for name, spec in PACKS.items():
        rec = record(name)
        with _lock:
            job = dict(_jobs[name])
        out.append({"id": name, "title": spec["title"], "version": rec["version"], "asset": rec["asset"], "bytes": rec["bytes"], "sha256": rec["sha256"], "present": installed(name, rec), "folder": str(target(name, rec)), "download": job})
    return {"packs": out, "folder": str(folder())}


def _unpack(archive: Path, top: str, into: Path) -> None:
    staging = Path(tempfile.mkdtemp(prefix=".pack-", dir=folder()))
    try:
        with tarfile.open(archive, "r:") as tar:
            members = tar.getmembers()
            for member in members:
                parts = member.name.split("/")
                if parts[0] != top or ".." in parts or member.name.startswith("/"):
                    raise ValueError(f"{member.name} is outside {top}/ in the archive")
                if not (member.isfile() or member.isdir()):
                    raise ValueError(f"{member.name} is neither a file nor a folder")
            tar.extractall(staging, members=members, filter="data")
        if into.is_dir():
            shutil.rmtree(into)
        os.replace(staging / top, into)
    finally:
        shutil.rmtree(staging, ignore_errors=True)


def _digest(path: Path, on_chunk=None) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
            if on_chunk:
                on_chunk(len(chunk))
    return h.hexdigest()


def install(name: str, archive: Path | None = None, progress=None) -> Path:
    rec = record(name)
    into = target(name, rec)
    local = archive or (Path(os.environ[_known(name)["archive_env"]]) if os.environ.get(_known(name)["archive_env"], "").strip() else None)
    with tempfile.TemporaryDirectory(dir=folder()) as work:
        path = local or Path(work) / rec["asset"]
        if local is None:
            request = urllib.request.Request(rec["url"], headers={"User-Agent": f"formfabric/{config.VERSION}"})
            done = 0
            with urllib.request.urlopen(request, timeout=120) as response, path.open("wb") as out:
                while True:
                    chunk = response.read(1 << 16)
                    if not chunk:
                        break
                    done += len(chunk)
                    if done > rec["bytes"]:
                        raise ValueError(f"the download is larger than {rec['asset']} ({rec['bytes']} bytes), so it was stopped")
                    out.write(chunk)
                    if progress:
                        progress(done)
        elif not path.is_file():
            raise ValueError(f"{path} is not a file")
        found = _digest(path)
        if found != rec["sha256"]:
            raise ValueError(f"{rec['asset']} has SHA-256 {found}, the record says {rec['sha256']}; nothing was installed")
        _unpack(path, _top(rec, name), into)
    (into / STAMP).write_text(rec["sha256"] + "\n", encoding="utf-8")
    for old in folder().glob(f"form3d-{name}-[0-9]*"):
        if old != into and old.is_dir() and not old.is_symlink():
            shutil.rmtree(old, ignore_errors=True)
    return into


def _run(name: str) -> None:
    def progress(done: int) -> None:
        with _lock:
            _jobs[name]["done"] = done

    try:
        install(name, progress=progress)
        with _lock:
            _jobs[name].update(state="done", error=None)
    except (OSError, ValueError, tarfile.TarError) as exc:
        with _lock:
            _jobs[name].update(state="failed", error=str(exc) if isinstance(exc, ValueError) else f"the pack could not be installed: {exc}")


def start(name: str) -> dict:
    rec = record(name)
    with _lock:
        if _jobs[name]["state"] == "running":
            return status()
        _jobs[name].update(state="running", done=0, total=rec["bytes"], error=None)
    threading.Thread(target=_run, args=(name,), name=f"formfabric-pack-{name}", daemon=True).start()
    return status()


def remove(name: str) -> dict:
    rec = record(name)
    shutil.rmtree(target(name, rec), ignore_errors=True)
    with _lock:
        _jobs[name].update(state="idle", done=0, error=None)
    return status()
