import asyncio
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from app import __version__  # noqa: E402
from app.services import agents, engine, mcp_tools, window_link  # noqa: E402

VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
CLIENT = {"name": ""}
LINKED = (
    " This stdio session hands every tool call to the open formfabric window's engine, so changes show in the window live and stay "
    "after this session ends."
)
ALONE = (
    " No formfabric window was open when this session started, so tool calls run in this session's own engine, which starts empty and "
    "is gone when the session ends: read-only tools answer, and tools that change the garment are refused. Every call looks for the "
    "window again, so once the person opens formfabric the calls go to the window's engine."
)
PROBE = {"jsonrpc": "2.0", "id": "formfabric-probe", "method": "ping"}


def log(message: str) -> None:
    print(f"[formfabric mcp] {message}", file=sys.stderr, flush=True)


def reply(req_id, result=None, error=None) -> str:
    body = {"jsonrpc": "2.0", "id": req_id}
    if error is not None:
        body["error"] = error
    else:
        body["result"] = result
    return json.dumps(body)


def handle(msg: dict) -> str | None:
    req_id, method, params = msg.get("id"), msg.get("method"), msg.get("params") or {}
    if req_id is None:
        return None
    if method == "initialize":
        info = params.get("clientInfo")
        CLIENT["name"] = agents.shown_name(info.get("name")) if isinstance(info, dict) else ""
        asked = params.get("protocolVersion")
        linked = window_link.relay(PROBE, CLIENT["name"], window_link.PROBE_SECONDS) is not None
        said = mcp_tools.INSTRUCTIONS + (LINKED if linked else ALONE)
        return reply(req_id, {"protocolVersion": asked if asked in VERSIONS else VERSIONS[0], "capabilities": {"tools": {}}, "serverInfo": {"name": "formfabric", "version": __version__}, "instructions": said})
    if method == "ping":
        return reply(req_id, {})
    if method == "tools/call":
        relayed = window_link.relay(msg, CLIENT["name"])
        if relayed is not None:
            return json.dumps(relayed)
    if method == "tools/call" and not engine.available() and mcp_tools.needs_engine(params.get("name")):
        return reply(req_id, error={"code": -32000, "message": engine.UNAVAILABLE})
    if method == "tools/list":
        return reply(req_id, {"tools": mcp_tools.tools()})
    if method == "tools/call":
        name, args = params.get("name"), params.get("arguments") or {}
        tool = next((t for t in mcp_tools.tools() if t["name"] == name), None)
        if tool is None:
            return reply(req_id, error={"code": -32602, "message": f"No tool named {name}"})
        if not isinstance(args, dict):
            return reply(req_id, mcp_tools.refusal(f"{name} takes its arguments as a JSON object."))
        return reply(req_id, asyncio.run(mcp_tools.call(name, args, tool, ask, CLIENT["name"])))
    return reply(req_id, error={"code": -32601, "message": f"Method not found: {method}"})


async def ask(tool: str, question: str, outside: bool) -> str | None:
    wait = agents.ASK_SECONDS + window_link.SPARE_SECONDS
    return await asyncio.to_thread(window_link.ask, tool, wait, question, outside, CLIENT["name"])


def main() -> int:
    sys.stdin.reconfigure(encoding="utf-8", errors="replace")
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    if not engine.available():
        log(engine.UNAVAILABLE)
    for line in sys.stdin:
        if not line.strip():
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            out = reply(None, error={"code": -32700, "message": "Parse error"})
        else:
            if not isinstance(msg, dict):
                out = reply(None, error={"code": -32600, "message": "Invalid request"})
            else:
                try:
                    out = handle(msg)
                except Exception as exc:
                    out = reply(msg.get("id"), error={"code": -32603, "message": f"{type(exc).__name__}: {exc}"})
        if out:
            sys.stdout.write(out + "\n")
            sys.stdout.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main())
