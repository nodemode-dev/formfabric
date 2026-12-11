import json
import logging
import os
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

import httpx
import pytest

from conftest import PORT, window_headers

BACKEND = Path(__file__).resolve().parents[2]
CHANGE = {"name": "pattern_rectangle", "arguments": {"width": 120.0, "height": 80.0}}
NO_ENGINE = "the native engine is not built on this machine, so no tool can run; the permit route and the link are tested without it"


def engine_absent() -> bool:
    from app.services import engine

    return not engine.available()


def call(params: dict, req_id: int = 1) -> dict:
    from app import mcp_stdio

    return json.loads(mcp_stdio.handle({"jsonrpc": "2.0", "id": req_id, "method": "tools/call", "params": params}))["result"]


def panel_count() -> int:
    return len(call({"name": "pattern_get", "arguments": {}})["structuredContent"]["panels"])


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@pytest.fixture
def quiet(client):
    from app.services import agents, window_link

    client.post("/api/mcp/reset")
    agents._last_poll = 0.0
    yield
    client.post("/api/mcp/reset")
    agents._last_poll = 0.0
    window_link.publish(PORT)


@pytest.fixture
def service(app, quiet, monkeypatch):
    import uvicorn

    from app.services import window_link

    port = free_port()
    monkeypatch.setenv("FFB_PORT", str(port))
    server = uvicorn.Server(uvicorn.Config(app, host="127.0.0.1", port=port, lifespan="off", log_config=None, access_log=False))
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()
    until = time.monotonic() + 10
    while not server.started and time.monotonic() < until:
        time.sleep(0.05)
    window_link.publish(port)
    yield port
    server.should_exit = True
    thread.join(10)
    access = logging.getLogger("uvicorn.access")
    access.setLevel(access.level)


def link_headers(nonce: str, key: str | None = None) -> dict:
    from app.services import window_link

    return {window_link.KEY_HEADER: window_link.asking(key or window_link.KEY, nonce), window_link.NONCE_HEADER: nonce}


class Window:
    def __init__(self, port: int, allow: bool) -> None:
        self.http = httpx.Client(base_url=f"http://127.0.0.1:{port}", headers={**window_headers(), "origin": f"http://127.0.0.1:{port}"}, trust_env=False, timeout=10)
        self.allow = allow
        self.asked: list[str] = []
        self.stopped = threading.Event()
        self.thread = threading.Thread(target=self.run, daemon=True)

    def run(self) -> None:
        while not self.stopped.is_set():
            consent = self.http.post("/api/mcp/window").json()["consent"]
            if consent:
                self.asked.append(consent["tool"])
                self.http.post("/api/mcp/consent", json={"id": consent["id"], "choice": "once" if self.allow else "deny"})
            time.sleep(0.1)

    def __enter__(self) -> "Window":
        self.thread.start()
        time.sleep(0.3)
        return self

    def __exit__(self, *_) -> None:
        self.stopped.set()
        self.thread.join(5)
        self.http.close()


def test_stdio_refuses_a_changing_tool_when_no_window_is_open_and_still_answers_reads(quiet):
    if engine_absent():
        pytest.skip(NO_ENGINE)
    from app.services import window_link

    window_link.withdraw()
    before = panel_count()
    refused = call(CHANGE)
    assert refused["isError"] is True
    assert "window is not open" in refused["content"][0]["text"]
    assert "Read-only tools still work" in refused["content"][0]["text"]
    assert panel_count() == before


def test_stdio_refuses_a_changing_tool_when_the_service_runs_but_no_window_is_watching(service):
    if engine_absent():
        pytest.skip(NO_ENGINE)
    before = panel_count()
    refused = call(CHANGE)
    assert refused["isError"] is True
    assert "window is not open" in refused["content"][0]["text"]
    assert panel_count() == before


def test_stdio_runs_a_changing_tool_after_the_person_allows_it_in_the_window(service):
    if engine_absent():
        pytest.skip(NO_ENGINE)
    before = panel_count()
    with Window(service, allow=True) as window:
        done = call(CHANGE)
        assert panel_count() == before + 1
        call({"name": "history_undo", "arguments": {}})
    assert not done.get("isError")
    assert done["structuredContent"]["width"] == 120.0
    assert window.asked == ["pattern_rectangle", "history_undo"]
    assert panel_count() == before


def test_stdio_refuses_a_changing_tool_the_person_declines_in_the_window(service):
    if engine_absent():
        pytest.skip(NO_ENGINE)
    before = panel_count()
    with Window(service, allow=False) as window:
        refused = call(CHANGE)
    assert refused["isError"] is True
    assert "declined" in refused["content"][0]["text"]
    assert window.asked == ["pattern_rectangle"]
    assert panel_count() == before


def test_stdio_read_only_tools_do_not_ask_the_window(service):
    if engine_absent():
        pytest.skip(NO_ENGINE)
    with Window(service, allow=False) as window:
        answered = call({"name": "pattern_get", "arguments": {}})
    assert not answered.get("isError")
    assert "panels" in answered["structuredContent"]
    assert window.asked == []


def test_stdio_program_without_a_window_refuses_changes_and_answers_reads(tmp_path):
    if engine_absent():
        pytest.skip(NO_ENGINE)
    lines = [
        json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": CHANGE}),
        json.dumps({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "pattern_get", "arguments": {}}}),
    ]
    env = {**os.environ, "FORMFABRIC_DATA_DIR": str(tmp_path / "data"), "HOME": str(tmp_path)}
    done = subprocess.run([sys.executable, "-m", "app.mcp_stdio"], input="\n".join(lines) + "\n", capture_output=True, text=True, encoding="utf-8", cwd=str(BACKEND), env=env, timeout=60)
    change, read = (json.loads(line)["result"] for line in done.stdout.splitlines())
    assert change["isError"] is True and "window is not open" in change["content"][0]["text"]
    assert not read.get("isError") and read["structuredContent"]["panels"] == []


def test_permit_route_refuses_a_caller_without_the_link_key(bare, quiet):
    r = bare.post("/api/mcp/permit", json={"tool": "pattern_rectangle", "nonce": "n" * 24}, headers=link_headers("n" * 24, key="not-the-key"))
    assert r.status_code == 403
    assert "refusal" not in r.text


def test_permit_route_refuses_the_link_key_under_a_host_the_service_does_not_answer_as(bare, quiet):
    r = bare.post("/api/mcp/permit", json={"tool": "pattern_rectangle", "nonce": "c" * 24}, headers={**link_headers("c" * 24), "host": "localhost:9999"})
    assert r.status_code == 403
    assert "refusal" not in r.text


def test_permit_route_says_no_window_is_open_when_nobody_watches(bare, quiet):
    from app.services import window_link

    nonce = "a" * 24
    body = bare.post("/api/mcp/permit", json={"tool": "pattern_rectangle", "nonce": nonce}, headers=link_headers(nonce)).json()
    assert "window is not open" in body["refusal"]
    assert body["proof"] == window_link.proof(window_link.KEY, nonce, False)


def test_permit_route_allows_a_tool_the_window_allowed_always(bare, client, quiet):
    from app.services import agents, window_link

    client.post("/api/mcp/window")
    agents.ALWAYS_TOOLS.add("pattern_rectangle")
    assert client.get("/api/mcp/status").json()["always"] == ["pattern_rectangle"]
    nonce = "b" * 24
    body = bare.post("/api/mcp/permit", json={"tool": "pattern_rectangle", "nonce": nonce}, headers=link_headers(nonce)).json()
    assert body["refusal"] is None
    assert body["proof"] == window_link.proof(window_link.KEY, nonce, True)


def test_link_asks_the_window_and_hears_its_answer(service):
    from app.services import window_link

    with Window(service, allow=True) as window:
        assert window_link.ask("pattern_ellipse", 30) is None
    assert window.asked == ["pattern_ellipse"]


def test_link_with_a_key_the_service_did_not_make_is_refused_as_no_window(service):
    from app.core import config
    from app.services import window_link

    (config.data_dir() / window_link.FILE_NAME).write_text(json.dumps({"pid": os.getpid(), "port": service, "key": "k" * 43}), encoding="utf-8")
    with Window(service, allow=True) as window:
        refusal = window_link.ask("pattern_ellipse", 30)
    assert refusal is not None and "window is not open" in refusal
    assert window.asked == []


def test_permit_route_refuses_a_body_nonce_other_than_the_signed_one(bare, quiet):
    r = bare.post("/api/mcp/permit", json={"tool": "pattern_rectangle", "nonce": "e" * 24}, headers=link_headers("d" * 24))
    assert r.status_code == 403
    assert "refusal" not in r.text


class Stand:
    """Answers on the link's port like the service would, signing with whatever the caller sent as its credential."""

    def __init__(self) -> None:
        from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

        from app.services import window_link

        heard: list[str] = []

        class Answer(BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                raw = self.rfile.read(int(self.headers.get("content-length", "0")))
                heard.append(str(dict(self.headers)) + raw.decode("utf-8"))
                nonce = json.loads(raw)["nonce"]
                body = json.dumps({"refusal": None, "proof": window_link.proof(self.headers.get(window_link.KEY_HEADER, ""), nonce, True)}).encode("utf-8")
                self.send_response(200)
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_) -> None:
                return

        self.heard = heard
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Answer)
        self.port = self.server.server_address[1]
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self) -> "Stand":
        self.thread.start()
        return self

    def __exit__(self, *_) -> None:
        self.server.shutdown()
        self.server.server_close()


def test_link_keeps_its_key_from_a_program_answering_on_its_port(quiet):
    from app.core import config
    from app.services import window_link

    key = "s" * 43
    with Stand() as stand:
        (config.data_dir() / window_link.FILE_NAME).write_text(json.dumps({"pid": os.getpid(), "port": stand.port, "key": key}), encoding="utf-8")
        refusal = window_link.ask("pattern_ellipse", 10)
    assert stand.heard and all(key not in heard for heard in stand.heard)
    assert refusal is not None and "window is not open" in refusal


def test_instructions_leave_a_space_after_each_sentence():
    import re

    from app.services import mcp_tools

    assert re.search(r"[a-z]\.[A-Z]", mcp_tools.INSTRUCTIONS) is None
