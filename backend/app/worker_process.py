"""`worker`: the engine without a window, for another program on this computer to start, use and stop. The words, the ready
line and the ways to stop are the same as FormSculpt's worker, so one starter serves both."""

import argparse
import contextlib
import json
import logging
import os
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
from collections.abc import Callable
from pathlib import Path

from app import __version__
from app.core import runtime, startup, worker

DATA_ENV = "FORMFABRIC_DATA_DIR"
PACKS_ENV = "FFB_PACKS_DIR"
MODELS_ENV = "FFB_MODELS_DIR"
APP_FILES = ("window-link.json", "preferences.json", "Garments")
IDLE = 900
GRACE = 5
LOOK = 0.5
ABOVE = os.getppid()


class CannotStart(RuntimeError):
    pass


class _Words(argparse.ArgumentParser):
    def error(self, message: str):
        raise CannotStart(f"{message[:1].upper()}{message[1:]}. See --help.")


def words() -> argparse.ArgumentParser:
    parser = _Words(prog="formfabric worker", allow_abbrev=False, description="Runs FormFabric's engine with no window, for another program on this computer. Prints one line of JSON when it is ready.")
    parser.add_argument("--data", required=True, metavar="FOLDER", help="the worker's own data folder (made when missing); never FormFabric's own")
    parser.add_argument("--allow", action="append", default=[], metavar="FOLDER", help="a folder whose files it may read and where it may write new ones, beside its own Agent folder; may be given again")
    parser.add_argument("--parent", type=int, metavar="PID", help="stop when this process is gone (default: the program that started the worker; 0 to keep running)")
    parser.add_argument("--idle", type=float, default=IDLE, metavar="SECONDS", help=f"stop after this long with no call (default {IDLE}; 0 for never)")
    parser.add_argument("--port", type=int, default=0, metavar="N", help="the port on 127.0.0.1 (default: any free one)")
    parser.add_argument("--packs", metavar="FOLDER", help="read the body and motion packs from this folder instead of the worker's own; never changed")
    return parser


def _folder(given: str, word: str) -> Path:
    path = Path(given).expanduser()
    if not path.is_absolute():
        raise CannotStart(f"{word} needs a full folder path, and {given} is not one.")
    return path


def _same(a: Path, b: Path) -> bool:
    try:
        return os.path.normcase(a) == os.path.normcase(b) or os.path.samefile(a, b)
    except OSError:
        return False


def app_data() -> Path:
    raw = os.environ.get(DATA_ENV, "").strip()
    return (Path(raw).expanduser() if raw else Path.home() / "Formfabric").resolve()


def own_data(given: str) -> Path:
    data = _folder(given, "--data").resolve()
    for theirs in (app_data(), (Path.home() / "Formfabric").resolve()):
        if any(_same(here, theirs) for here in (data, *data.parents)):
            raise CannotStart(f"{data} is in FormFabric's own data folder. Give the worker a folder of its own.")
    if any((data / name).exists() for name in APP_FILES):
        raise CannotStart(f"{data} is the data folder of a FormFabric window. Give the worker a folder of its own.")
    try:
        data.mkdir(mode=0o700, parents=True, exist_ok=True)
    except OSError as error:
        raise CannotStart(f"The worker cannot use the folder {data} ({error.strerror}).") from None
    return data


def allowed(given: list[str]) -> list[str]:
    found = []
    for item in given:
        path = _folder(item, "--allow")
        if not path.is_dir():
            raise CannotStart(f"--allow names {item}, which is not a folder.")
        real = Path(os.path.realpath(path))
        if real == real.parent:
            raise CannotStart(f"--allow names {item}, which would let the worker use every file on the disk. Name a smaller folder.")
        found.append(str(real))
    return found


def _parent_of(pid: int) -> int:
    try:
        told = subprocess.run(["ps", "-o", "ppid=", "-p", str(pid)], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=5, check=False)
        return int(told.stdout.strip() or 0)
    except (OSError, ValueError, subprocess.SubprocessError):
        return 0


def _one_file() -> str:
    unpacked = getattr(sys, "_MEIPASS", "")
    return unpacked if os.path.basename(unpacked).startswith("_MEI") else ""


def starter() -> int:
    """The program that started the worker. A one-file build runs under its own unpacking process, so there it is that process's parent."""
    pid = os.getppid()
    if os.name != "nt" and _one_file():
        pid = _parent_of(pid)
    return pid if pid > 1 else 0


def bind(port: int) -> socket.socket:
    from app.core.config import BACKEND_PORT

    if port == BACKEND_PORT:
        raise CannotStart(f"Port {port} is FormFabric's own. Give the worker another one, or leave --port out.")
    if not 0 <= port <= 65535:
        raise CannotStart(f"{port} is not a port.")
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    if hasattr(socket, "SO_EXCLUSIVEADDRUSE"):
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
    try:
        sock.bind(("127.0.0.1", port))
    except OSError:
        sock.close()
        raise CannotStart(f"Port {port} on 127.0.0.1 is in use." if port else "There is no free port on 127.0.0.1.") from None
    return sock


def own_environment(data: Path, theirs: Path, packs: Path | None) -> None:
    for name in [k for k in os.environ if k.startswith("FFB_")] + [startup.SHELL_ENV]:
        os.environ.pop(name, None)
    os.environ[DATA_ENV] = str(data)
    os.environ[PACKS_ENV] = str(packs or data / "packs")
    os.environ[MODELS_ENV] = str(theirs / "models")


def _publish(path: Path, text: str) -> None:
    fresh = path.with_name(f"{path.name}.{os.getpid()}")
    with os.fdopen(os.open(fresh, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w", encoding="utf-8") as out:
        out.write(text + "\n")
    os.replace(fresh, path)


def _log_config(data: Path) -> dict:
    conf = runtime.server_log_config(data)
    conf["handlers"] = {"file": conf["handlers"]["file"]}
    for name in ("uvicorn", "uvicorn.access"):
        conf["loggers"][name]["handlers"] = ["file"]
    return conf


def main(args: list[str]) -> int:
    told, sys.stdout = sys.stdout, sys.stderr

    def tell(record: dict) -> None:
        with contextlib.suppress(OSError, ValueError):
            told.write(json.dumps(record) + "\n")
            told.flush()

    if "-h" in args or "--help" in args:
        words().print_help(told)
        return 0
    try:
        return run(args, tell)
    except CannotStart as error:
        print(f"[formfabric worker] {error}", file=sys.stderr)
        tell({"ready": False, "app": "formfabric", "error": str(error)})
        return 2


def run(args: list[str], tell: Callable) -> int:
    asked = words().parse_args(args)
    if asked.idle < 0:
        raise CannotStart("--idle is a number of seconds, 0 or more.")
    theirs, data, folders = app_data(), own_data(asked.data), allowed(asked.allow)
    packs = _folder(asked.packs, "--packs") if asked.packs else None
    if packs is not None and not packs.is_dir():
        raise CannotStart(f"--packs names {asked.packs}, which is not a folder.")
    if not worker.allows_agents(theirs):
        raise CannotStart("Other programs are switched off in FormFabric (Preferences, Plugins, Allow outside agents). Switch that on there, then try again.")
    own_environment(data, theirs, packs)
    parent = starter() if asked.parent is None else asked.parent
    if parent and not startup.alive(parent):
        raise CannotStart(f"The process {parent} that --parent names is not running.")
    sock = bind(asked.port)
    try:
        startup.keep_errors(runtime.start_logging(data).parent)
        startup.claim(data, parent)
    except startup.Busy as error:
        raise CannotStart(str(error)) from None
    except OSError as error:
        raise CannotStart(f"The worker cannot use the folder {data} ({error.strerror}).") from None

    from app.core import agent_key

    def finish() -> None:
        agent_key.withdraw()
        if startup.read_lock(data / startup.LOCK_NAME).get("pid") == os.getpid():
            (data / worker.FILE_NAME).unlink(missing_ok=True)
        runtime.release(data)

    try:
        return _serve(sock, data, theirs, folders, parent, asked.idle, tell, finish)
    finally:
        finish()


def _serve(sock: socket.socket, data: Path, theirs: Path, folders: list[str], parent: int, idle: float, tell: Callable, finish: Callable) -> int:
    import uvicorn

    port = sock.getsockname()[1]
    os.environ["FFB_PORT"] = str(port)
    url = f"http://127.0.0.1:{port}"
    log = logging.getLogger("formfabric")
    worker.start(theirs, folders)

    from app.core import agent_key
    from app.main import app
    from app.services import agent_paths, engine

    if not engine.available():
        raise CannotStart("The engine module is not built. Run ./formfabric engine build, then start the worker again.")

    class Server(uvicorn.Server):
        @contextlib.contextmanager
        def capture_signals(self):
            yield

        async def startup(self, sockets=None) -> None:
            await super().startup(sockets=sockets)
            if self.started:
                record = {"ready": True, "app": "formfabric", "version": __version__, "url": url, "mcp": f"{url}/api/mcp", "port": port, "pid": os.getpid(),
                          "data": str(data), "key_file": str(agent_key.path_in(data)), "agent_folder": str(agent_paths.agent_dir()),
                          "folders": folders, "parent": parent or None, "idle_seconds": idle}
                _publish(data / worker.FILE_NAME, json.dumps(record))
                tell(record)

    stopping = threading.Event()

    def stop(why: str) -> None:
        if stopping.is_set():
            return
        stopping.set()
        server.should_exit = True
        threading.Thread(target=end_soon, name="formfabric-worker-end", daemon=True).start()
        log.info("the worker is stopping: %s", why)

    def end_soon() -> None:
        time.sleep(GRACE)
        finish()
        _leave()

    def watch_idle() -> None:
        while not stopping.wait(LOOK):
            if worker.USE.idle() >= idle:
                stop(f"no call for {idle:g} seconds")

    server = Server(uvicorn.Config(app, host="127.0.0.1", port=port, log_level="info", log_config=_log_config(data), timeout_graceful_shutdown=GRACE - 1))
    worker.on_stop(stop)
    for name in ("SIGTERM", "SIGINT", "SIGBREAK"):
        if hasattr(signal, name):
            signal.signal(getattr(signal, name), lambda number, _frame: stop(f"signal {number}"))
    if parent:
        startup.watch(parent, lambda: stop(f"the program that started it is gone (process {parent})"))
    if idle:
        threading.Thread(target=watch_idle, name="formfabric-worker-idle", daemon=True).start()
    server.run(sockets=[sock])
    if not server.started and not stopping.is_set():
        raise CannotStart(f"The worker could not start. Its log is in {data / 'Logs'}.")
    finish()
    _leave()
    return 0


def _leave() -> None:
    if _one_file() and os.getppid() != ABOVE:
        shutil.rmtree(_one_file(), ignore_errors=True)
    logging.shutdown()
    os._exit(0)
