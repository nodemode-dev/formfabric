import os
import re
import time

import pytest

from test_mcp_standard import agent_call, fresh, text_of, tool  # noqa: F401

LOOKS_LIKE_A_PATH = re.compile(r"\b(path|paths|folder|folders|image)\b", re.I)
READ_AND_NOT_A_PATH = {"sim_settings device", "bake_run maps", "link_start file"}
CHANGES_ONLY_THE_PROJECT = {
    "body.remove", "cache.merge", "cache.remove", "colorway.delete", "component.remove", "fabric.delete", "file.new", "finish.delete",
    "hardware.delete", "key.remove", "motion.remove", "pattern.delete", "pattern.delete_point", "pattern.notch_delete", "print.delete",
    "sample.load", "sew.delete", "snapshot.remove", "stitch.delete", "style.delete", "tack.delete", "zipper.delete",
}


def every_tool() -> list[dict]:
    from app.services import mcp_tools

    return [t for t in mcp_tools.tools() if not t["name"].startswith("assist_")]


def walk(spec: dict, at: tuple = ()):
    for key, inner in (spec.get("properties") or {}).items():
        yield at + (key,), inner
        yield from walk(inner, at + (key,))


def marked(spec: dict) -> bool:
    from app.services import agent_paths

    return agent_paths.MARK in spec or any(agent_paths.MARK in inner for _, inner in walk(spec))


def takes_text(spec: dict) -> bool:
    kinds = spec.get("type")
    kinds = kinds if isinstance(kinds, list) else [kinds]
    return kinds == [None] or "string" in kinds or ("array" in kinds and (spec.get("items") or {}).get("type") == "string")


def test_every_argument_described_as_a_path_carries_the_path_mark():
    unmarked = [f"{t['name']} {'.'.join(at)}" for t in every_tool() for at, spec in walk(t["inputSchema"])
                if takes_text(spec) and LOOKS_LIKE_A_PATH.search(spec.get("description", "")) and not marked(spec)]
    assert sorted(set(unmarked) - READ_AND_NOT_A_PATH) == []


def test_every_marked_file_argument_belongs_to_a_command_the_gate_checks():
    from app.services import agent_paths, mcp_tools

    seen: dict[str, set[str]] = {}
    for t in every_tool():
        for kind in mcp_tools.path_keys(t["name"], t).values():
            seen.setdefault(kind, set()).add(mcp_tools.command_of(t["name"]))
    assert set(seen) <= {agent_paths.FILE, agent_paths.FOLDER, agent_paths.REF}
    assert seen[agent_paths.FILE] == agent_paths.READS | agent_paths.WRITES | {"component.save"}
    assert seen[agent_paths.FOLDER] <= set(agent_paths.WINDOW_ONLY)


def test_path_arguments_are_found_by_their_mark_not_their_name():
    from app.services import agent_paths, mcp_tools

    def keys(name):
        return mcp_tools.path_keys(name, tool(name))

    assert keys("print_add")[("image",)] == agent_paths.REF
    assert keys("component_insert")[("from",)] == agent_paths.REF
    assert keys("component_swap")[("with",)] == agent_paths.REF
    assert keys("fabric_create")[("look", "front", "maps", "normal")] == agent_paths.REF
    assert keys("stage_set")[("background", "image")] == agent_paths.REF
    assert keys("file_save")[("path",)] == agent_paths.FILE


def test_every_command_that_changes_files_without_a_path_argument_is_classified():
    from app.services import agent_paths, mcp_tools

    unclassified = sorted(mcp_tools.command_of(t["name"]) for t in every_tool()
                          if (t.get("annotations") or {}).get("destructiveHint") and agent_paths.FILE not in mcp_tools.path_keys(t["name"], t).values()
                          and mcp_tools.command_of(t["name"]) not in agent_paths.STORED_WRITES | set(agent_paths.WINDOW_ONLY) | CHANGES_ONLY_THE_PROJECT)
    assert unclassified == []
    assert {"library.add", "library.remove", "component.save"} <= agent_paths.STORED_WRITES
    from app.services import agents

    assert {c.replace(".", "_") for c in agent_paths.STORED_WRITES} <= agents.NO_ALWAYS


def outside_image(tmp_path):
    picture = tmp_path / f"private-{time.time_ns()}.png"
    picture.write_bytes(b"\x89PNG\r\n\x1a\n")
    return picture


@pytest.mark.parametrize("name, args", [
    ("print_add", lambda p: {"panel": 1, "image": str(p), "size": [10.0, 10.0]}),
    ("print_set", lambda p: {"print": 1, "image": str(p)}),
    ("component_insert", lambda p: {"from": str(p)}),
    ("component_check", lambda p: {"id": 1, "with": str(p)}),
    ("fabric_update", lambda p: {"id": 1, "look": {"front": {"maps": {"normal": str(p)}}}}),
    ("stage_set", lambda p: {"background": {"image": str(p)}}),
    ("stage_set", lambda p: {"hdri": str(p)}),
])
def test_a_file_an_argument_points_at_outside_the_agent_folders_is_named_and_asked_every_time(fresh, tmp_path, name, args):
    picture = outside_image(tmp_path)
    result, asked = agent_call(name, args(picture), choice="deny")
    assert result["isError"] is True and len(asked) == 1
    assert "Outside the agent folders" in asked[0]["question"] and str(picture.resolve()) in asked[0]["question"]
    assert asked[0]["always"] is False


def test_a_library_id_is_not_mistaken_for_a_path(fresh):
    result, asked = agent_call("component_insert", {"from": "component/sleeve-l"}, choice="deny")
    assert result["isError"] is True and len(asked) == 1 and "Outside" not in asked[0]["question"]


@pytest.mark.parametrize("given", ["../../secret.png", "maps/../../secret.png", "~/secret.png"])
def test_a_relative_reference_that_climbs_out_is_refused_before_asking(fresh, given):
    result, asked = agent_call("fabric_update", {"id": 1, "look": {"front": {"maps": {"normal": given}}}}, choice="once")
    assert result["isError"] is True and asked == []


def test_a_reference_into_formfabrics_own_data_folder_is_refused(fresh):
    from app.core import agent_key, config

    result, asked = agent_call("print_set", {"print": 1, "image": str(agent_key.path_in(config.data_dir()))}, choice="once")
    assert result["isError"] is True and "data folder" in text_of(result) and asked == []


def test_a_write_into_the_library_folders_is_asked_every_time_even_after_always(fresh, monkeypatch):
    from app.services import mcp_tools

    ran: list[str] = []
    monkeypatch.setattr(mcp_tools, "dispatch", lambda name, args: ran.append(name) or {"ok": True, "result": {}})
    first, asked = agent_call("library_add", {"kind": "garment", "name": "probe"}, choice="always")
    second, again = agent_call("library_add", {"kind": "garment", "name": "probe"}, choice="deny")
    assert asked[0]["always"] is False and "library folders" in asked[0]["question"]
    assert len(again) == 1 and second["isError"] is True and ran == ["library_add"]


def test_an_in_app_tab_is_asked_before_writing_into_the_library_folders(fresh, monkeypatch):
    import asyncio

    from app.services import agents, mcp_tools

    monkeypatch.setattr(mcp_tools, "dispatch", lambda name, args: {"ok": True, "result": {}})
    asked: list[dict] = []

    async def ask(t, question, outside):
        return await agents.permit(t, True, question, outside, "tab")

    async def run():
        task = asyncio.ensure_future(mcp_tools.call("library_remove", {"id": "fabric/x"}, tool("library_remove"), ask, "tab"))
        while not task.done():
            agents.seen()
            waiting = agents.pending()
            if waiting:
                asked.append(waiting)
                agents.answer(waiting["id"], "deny")
            await asyncio.sleep(0.01)
        return task.result()

    result = asyncio.run(run())
    assert result["isError"] is True and len(asked) == 1 and asked[0]["always"] is False


def case_blind(folder) -> bool:
    flipped = str(folder).swapcase()
    return os.path.exists(flipped) and os.path.samefile(flipped, folder)


def test_inside_compares_folders_by_identity_not_by_spelling(tmp_path):
    from app.services import agent_paths

    granted = tmp_path / "Granted"
    (granted / "deep").mkdir(parents=True)
    linked = tmp_path / "via-link"
    linked.symlink_to(granted)
    assert agent_paths.inside(str(granted / "deep" / "new.svg"), [str(linked)])
    assert not agent_paths.inside(str(tmp_path / "Granted2" / "x.svg"), [str(granted)])
    if not case_blind(granted):
        pytest.skip("this filesystem tells letter case apart")
    assert agent_paths.inside(str(granted / "deep").swapcase() + "/new.svg", [str(granted)])


def test_the_data_folder_stays_closed_when_its_name_is_spelled_in_other_letter_case(fresh):
    from app.core import config
    from app.services import agent_paths, mcp_tools

    data = config.data_dir().resolve()
    if not case_blind(data):
        pytest.skip("this filesystem tells letter case apart")
    kept = data / f"kept-{time.time_ns()}.ffbrc"
    kept.write_bytes(b"x")
    try:
        with pytest.raises(agent_paths.Refused, match="data folder"):
            agent_paths.plan("file.open", {"path": str(kept).swapcase()}, mcp_tools.path_keys("file_open", tool("file_open")))
    finally:
        kept.unlink()
