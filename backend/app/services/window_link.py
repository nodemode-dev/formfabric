import hashlib
import hmac
import json
import os
import secrets
import time
import urllib.error
import urllib.request
from pathlib import Path

from app.core import config

FILE_NAME = "window-link.json"
KEY_HEADER = "x-ffb-link"
NONCE_HEADER = "x-ffb-link-nonce"
KEY = secrets.token_urlsafe(32)
ROUTE = "/api/mcp/permit"
SPARE_SECONDS = 15.0
NO_WINDOW = (
    "The formfabric window is not open, so nobody can approve a change from this agent and the change was not made. "
    "Read-only tools still work. Ask the person to open formfabric and allow agents there, then retry."
)
NO_ANSWER = (
    "The formfabric window did not answer the request to approve this change, so it was not made. "
    "Read-only tools still work. Ask the person to check the formfabric window, then retry."
)
RELAY_ROUTE = "/api/mcp/relay"
RELAY_SECONDS = 3600.0
PROBE_SECONDS = 5.0
NONCE_SECONDS = 600.0
LOST = (
    "The formfabric window's engine stopped answering during this call, so it may or may not have been made. "
    "Check with a read-only tool such as pattern_get before retrying."
)
_DIRECT = urllib.request.build_opener(urllib.request.ProxyHandler({}))
_relay_nonces: dict[str, float] = {}


def _path() -> Path:
    return config.data_dir() / FILE_NAME


def _read() -> dict:
    try:
        found = json.loads(_path().read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return found if isinstance(found, dict) else {}


def publish(port: int) -> None:
    path = _path()
    fresh = path.with_name(f"{FILE_NAME}.{os.getpid()}")
    handle = os.open(fresh, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(handle, "w", encoding="utf-8") as out:
        json.dump({"pid": os.getpid(), "port": port, "key": KEY}, out)
    os.replace(fresh, path)


def withdraw() -> None:
    if _read().get("pid") != os.getpid():
        return
    try:
        _path().unlink()
    except OSError:
        return


def _sign(key: str, message: str) -> str:
    return hmac.new(key.encode("utf-8"), message.encode("utf-8"), hashlib.sha256).hexdigest()


def asking(key: str, nonce: str) -> str:
    return _sign(key, f"ask\n{nonce}")


def key_ok(given: str, nonce: str) -> bool:
    return 16 <= len(nonce) <= 64 and hmac.compare_digest(given.encode("utf-8"), asking(KEY, nonce).encode("utf-8"))


def proof(key: str, nonce: str, allowed: bool) -> str:
    return _sign(key, f"verdict\n{nonce}\n{'allow' if allowed else 'refuse'}")


def ask(tool: str, wait: float, question: str = "", paths: bool = False, who: str = "") -> str | None:
    found = _read()
    port, key = found.get("port"), found.get("key")
    if not isinstance(port, int) or isinstance(port, bool) or not 0 < port < 65536 or not isinstance(key, str) or not key:
        return NO_WINDOW
    nonce = secrets.token_urlsafe(18)
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}{ROUTE}",
        data=json.dumps({"tool": tool, "nonce": nonce, "question": question, "paths": paths, "who": who}).encode("utf-8"),
        headers={"content-type": "application/json", KEY_HEADER: asking(key, nonce), NONCE_HEADER: nonce},
        method="POST",
    )
    try:
        with _DIRECT.open(request, timeout=wait) as response:
            body = json.loads(response.read())
    except TimeoutError:
        return NO_ANSWER
    except (OSError, ValueError):
        return NO_WINDOW
    if not isinstance(body, dict):
        return NO_WINDOW
    refusal = body.get("refusal")
    allowed = refusal is None
    if not hmac.compare_digest(str(body.get("proof", "")).encode("utf-8"), proof(key, nonce, allowed).encode("utf-8")):
        return NO_WINDOW
    return None if allowed else str(refusal)


def _digest_of(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def relay_sign(key: str, nonce: str, raw: bytes) -> str:
    return _sign(key, f"relay\n{nonce}\n{_digest_of(raw)}")


def relay_ok(given: str, nonce: str, raw: bytes) -> bool:
    if not 16 <= len(nonce) <= 64 or not hmac.compare_digest(given.encode("utf-8"), relay_sign(KEY, nonce, raw).encode("utf-8")):
        return False
    now = time.monotonic()
    for old in [n for n, until in _relay_nonces.items() if until < now]:
        del _relay_nonces[old]
    if nonce in _relay_nonces:
        return False
    _relay_nonces[nonce] = now + NONCE_SECONDS
    return True


def relayed(key: str, nonce: str, reply: str) -> str:
    return _sign(key, f"relayed\n{nonce}\n{_digest_of(reply.encode('utf-8'))}")


def relay(message: dict, who: str = "", wait: float = RELAY_SECONDS) -> dict | None:
    """Hand one JSON-RPC message to the open window's engine; None when no window engine of this data folder answers, so nothing was run there."""
    found = _read()
    port, key = found.get("port"), found.get("key")
    if not isinstance(port, int) or isinstance(port, bool) or not 0 < port < 65536 or not isinstance(key, str) or not key:
        return None
    nonce = secrets.token_urlsafe(18)
    raw = json.dumps({"message": message, "who": who}).encode("utf-8")
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}{RELAY_ROUTE}",
        data=raw,
        headers={"content-type": "application/json", KEY_HEADER: relay_sign(key, nonce, raw), NONCE_HEADER: nonce},
        method="POST",
    )
    try:
        with _DIRECT.open(request, timeout=wait) as response:
            body = json.loads(response.read())
    except urllib.error.HTTPError as exc:
        if exc.code in (403, 404):
            return None
        return {"jsonrpc": "2.0", "id": message.get("id"), "error": {"code": -32000, "message": LOST}}
    except (urllib.error.URLError, ValueError):
        return None
    except OSError:
        return {"jsonrpc": "2.0", "id": message.get("id"), "error": {"code": -32000, "message": LOST}}
    reply = body.get("reply") if isinstance(body, dict) else None
    if not isinstance(reply, str) or not hmac.compare_digest(str(body.get("proof", "")).encode("utf-8"), relayed(key, nonce, reply).encode("utf-8")):
        return None
    try:
        out = json.loads(reply)
    except ValueError:
        return None
    return out if isinstance(out, dict) else None
