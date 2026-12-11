import json

import pytest

ASSIST = {"assist_size", "assist_size_chart", "assist_fabric", "assist_pattern", "assist_yardage", "assist_catalogue"}


def rpc(bare, method, params=None, req_id=1):
    msg = {"jsonrpc": "2.0", "id": req_id, "method": method}
    if params is not None:
        msg["params"] = params
    body = bare.post("/api/mcp", json=msg).json()
    assert body["id"] == req_id
    return body


@pytest.fixture
def bare(agent):
    return agent


def stdio(msg):
    from app import mcp_stdio

    return json.loads(mcp_stdio.handle(msg))


def test_the_six_assistant_tools_are_listed_as_read_only_over_http_mcp(bare):
    tools = {t["name"]: t for t in rpc(bare, "tools/list")["result"]["tools"] if t["name"].startswith("assist_")}
    assert set(tools) == ASSIST
    for t in tools.values():
        assert t["annotations"]["readOnlyHint"] is True and t["annotations"]["destructiveHint"] is False
        assert t["inputSchema"]["type"] == "object"


def test_a_size_question_over_mcp_is_answered_from_the_documented_chart_without_asking_the_window(bare):
    reply = rpc(bare, "tools/call", {"name": "assist_size", "arguments": {"category": "women_tops", "chest": 92, "waist": 74, "hip": 100, "system": "UK"}})
    answer = reply["result"]["structuredContent"]
    assert "isError" not in reply["result"]
    assert answer["size"] == "M"
    assert answer["label"] == "12-14"
    assert answer["labels"]["US"] == "8-10" and answer["labels"]["EU"] == "38-40"


def test_the_http_route_and_the_mcp_tool_give_the_same_sewing_plan(client, bare):
    args = {"garment": "make a kurta for men in size L", "fabric_width": 110}
    over_route = client.post("/api/assist/pattern", json=args).json()
    over_mcp = rpc(bare, "tools/call", {"name": "assist_pattern", "arguments": args})["result"]["structuredContent"]
    assert over_route == over_mcp
    assert over_route["garment"] == "kurta" and over_route["size"] == "L" and over_route["who"] == "men"


def test_stdio_and_http_give_the_same_fabric_advice(bare):
    args = {"text": "monsoon office", "budget": "low"}
    over_http = rpc(bare, "tools/call", {"name": "assist_fabric", "arguments": args})["result"]["structuredContent"]
    over_stdio = stdio({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "assist_fabric", "arguments": args}})["result"]["structuredContent"]
    assert over_http == over_stdio
    assert [p["cost"] for p in over_http["picks"]] == ["low"] * len(over_http["picks"])


def test_a_measurement_out_of_range_is_refused_with_the_field_named(client):
    r = client.post("/api/assist/size", json={"category": "men_tops", "chest": 900})
    assert r.status_code == 400
    assert "chest" in r.json()["detail"] and "200" in r.json()["detail"]


def test_an_unknown_argument_is_refused_by_name_over_mcp(bare):
    reply = rpc(bare, "tools/call", {"name": "assist_yardage", "arguments": {"garment": "shirt", "colour": "blue"}})
    assert reply["result"]["isError"] is True
    assert "colour" in reply["result"]["structuredContent"]["message"]


def test_an_unknown_assistant_route_names_the_routes_that_exist(client):
    r = client.post("/api/assist/horoscope", json={})
    assert r.status_code == 404
    for name in ("size", "chart", "fabric", "pattern", "yardage"):
        assert name in r.json()["detail"]


def test_only_the_window_may_post_to_the_assistant_route(bare):
    r = bare.post("/api/assist/size", json={"chest": 92})
    assert r.status_code == 403


def test_the_catalogue_route_counts_52_garments_79_uses_69_fabrics_and_13_systems(client):
    body = client.get("/api/assist").json()
    assert (len(body["garments"]), len(body["uses"]), len(body["fabrics"]), len(body["systems"]), len(body["categories"])) == (52, 79, 69, 13, 6)


def test_assistant_tools_answer_over_stdio_even_when_the_engine_is_absent():
    from app.services import engine

    if engine.available():
        pytest.skip("the native engine is built here; the engine-absent path is run in CI")
    body = stdio({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "assist_yardage", "arguments": {"garment": "tote bag"}}})
    assert body["result"]["structuredContent"]["garment"] == "tote_bag"
    assert body["result"]["structuredContent"]["yardage"]["buy_metres"] > 0
