"""What a worker, the engine without a window, allows the program that started it. Nothing here applies until start() is
called, and only worker_process.py calls it, so the app's own engine is not changed by it."""

import json
import threading
import time
from pathlib import Path

FILE_NAME = "worker.json"
STOP_PATH = "/api/worker/stop"
VIEW = "{tool} plays cloth in the 3D View, and this is a worker with no window. Get the frames from export_run with animation instead."
SHOT = "{tool} changes the project open in FormShot, and only the FormFabric window does that. This is a worker with no window: write a .glb with export_run instead."
LINK = "{tool} keeps writing into a folder after the call, and only the FormFabric window does that. This is a worker with no window: write the file with export_run instead."
NEEDS_WINDOW = {
    "capture.write": "{tool} saves a picture or a film of the window, and this is a worker with no window. Use bake_run or schematic_export instead.",
    "cache.frame": VIEW,
    "anim.play": VIEW,
    "anim.pause": VIEW,
    "link.start": LINK,
    "link.stop": LINK,
    "formshot.send": SHOT,
    "formshot.stop": SHOT,
    "library.set_roots": "{tool} stores folders for later use, and a person chooses those in the FormFabric window. Start the worker with --allow and the folder instead.",
}
_STATE: dict = {"on": False, "theirs": None, "folders": [], "stop": None}


class Use:
    """How many calls are running and when the last one ended."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._running = 0
        self._ended = time.monotonic()

    def __enter__(self) -> None:
        with self._lock:
            self._running += 1

    def __exit__(self, *_) -> None:
        with self._lock:
            self._running -= 1
            self._ended = time.monotonic()

    def busy(self) -> bool:
        return self._running > 0

    def idle(self) -> float:
        with self._lock:
            return 0.0 if self._running else time.monotonic() - self._ended


USE = Use()


class CountUse:
    def __init__(self, app) -> None:
        self.app = app

    async def __call__(self, scope, receive, send) -> None:
        if scope["type"] != "http" or scope.get("ffb_caller") != "agent":
            await self.app(scope, receive, send)
            return
        with USE:
            await self.app(scope, receive, send)


def start(theirs: Path, folders: list[str]) -> None:
    _STATE.update(on=True, theirs=Path(theirs), folders=list(folders))


def on() -> bool:
    return bool(_STATE["on"])


def folders() -> list[str]:
    return list(_STATE["folders"])


def theirs() -> Path | None:
    """The data folder of the FormFabric the person uses."""
    return _STATE["theirs"]


def allows_agents(data: Path) -> bool:
    """The person's own switch for other programs, read from the file without its keychain seal: only an off counts."""
    try:
        found = json.loads((data / "preferences.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return True
    return not (isinstance(found, dict) and found.get("agentsAllowed") is False)


def prefs() -> dict:
    return {"agentsAllowed": allows_agents(_STATE["theirs"]), "seal": "unavailable", "sealBroken": False, "sealWasBroken": False}


def hidden(command: str) -> bool:
    return on() and command in NEEDS_WINDOW


def refusal(command: str, tool: str) -> str | None:
    return NEEDS_WINDOW[command].format(tool=tool) if hidden(command) else None


def outside(tool: str, files: list[str]) -> str:
    return f"{tool} would use {', '.join(files)}, which is outside this worker's folders. Use its Agent folder, or start the worker with --allow and that folder."


def on_stop(call) -> None:
    _STATE["stop"] = call


def stop(why: str) -> None:
    if _STATE["stop"] is not None:
        _STATE["stop"](why)
