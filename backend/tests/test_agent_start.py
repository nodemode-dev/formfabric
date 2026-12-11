import json
import subprocess
import sys
from pathlib import Path

import pytest

NPM_SHIM = r"""@ECHO off
GOTO start
:find_dp0
SET dp0=%~dp0
EXIT /b
:start
SETLOCAL
CALL :find_dp0

IF EXIST "%dp0%\node.exe" (
  SET "_prog=%dp0%\node.exe"
) ELSE (
  SET "_prog=node"
  SET PATHEXT=%PATHEXT:;.JS;=;%
)

endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\node_modules\@anthropic-ai\claude-code\cli.js" %*
"""
EXE_SHIM = "@ECHO off\r\n\"%~dp0\\node_modules\\tool\\bin\\tool.exe\"   %*\r\n"
PNPM_SHIM = ('@SETLOCAL\r\n@IF NOT DEFINED NODE_PATH (\r\n  @SET "NODE_PATH=C:\\pnpm\\global\\5\\node_modules"\r\n) ELSE (\r\n'
             '  @SET "NODE_PATH=%NODE_PATH%;C:\\pnpm\\global\\5\\node_modules"\r\n)\r\n@IF EXIST "%~dp0\\node.exe" (\r\n'
             '  "%~dp0\\node.exe"  "%~dp0\\global\\5\\node_modules\\@anthropic-ai\\claude-code\\cli.js" %*\r\n) ELSE (\r\n'
             '  @SET PATHEXT=%PATHEXT:;.JS;=;%\r\n  node  "%~dp0\\global\\5\\node_modules\\@anthropic-ai\\claude-code\\cli.js" %*\r\n)\r\n')
BRACKETED = "C:\\Program Files (x86)\\tools\\claude.cmd"
INCHES = 'make the hem 2" longer & add a pocket'
WIN = "win32"


def fish_words(script: str) -> list[str]:
    words: list[str] = []
    word, i, quoted, started = "", 0, False, False
    while i < len(script):
        ch = script[i]
        if quoted:
            if ch == "\\" and i + 1 < len(script) and script[i + 1] in "\\'":
                word += script[i + 1]
                i += 2
                continue
            if ch == "'":
                quoted = False
            else:
                word += ch
        elif ch == "'":
            quoted, started = True, True
        elif ch == " ":
            if started:
                words.append(word)
            word, started = "", False
        else:
            word += ch
            started = True
        i += 1
    assert not quoted, "the fish command line leaves a quote open"
    if started:
        words.append(word)
    return words


def npm_install(tmp_path: Path, node_beside: bool = True) -> Path:
    shim = tmp_path / "claude.cmd"
    shim.write_text(NPM_SHIM, encoding="utf-8")
    script = tmp_path / "node_modules" / "@anthropic-ai" / "claude-code" / "cli.js"
    script.parent.mkdir(parents=True)
    script.write_text("", encoding="utf-8")
    if node_beside:
        (tmp_path / "node.exe").write_bytes(b"")
    return shim


@pytest.mark.parametrize("message", ["C:\\patterns\\", "it's 2\\' wide", 'a "quoted" hem'])
def test_a_claude_code_first_message_reaches_claude_intact_under_fish(monkeypatch, message):
    from app.services import claude_code

    monkeypatch.setenv("SHELL", "/opt/fish/bin/fish")
    argv = claude_code.argv("/opt/claude/bin/claude", message, env={"SHELL": "/opt/fish/bin/fish"})
    assert argv[:3] == ["/opt/fish/bin/fish", "-l", "-c"]
    words = fish_words(argv[3])
    assert words[0] == "exec"
    assert words[-1] == message
    assert json.loads(words[words.index("--mcp-config") + 1])["mcpServers"]["formfabric"]["type"] == "http"


def test_a_chat_message_ending_in_a_backslash_reaches_claude_intact_under_fish(monkeypatch):
    from app.services import cmd_chat

    monkeypatch.setenv("SHELL", "/opt/fish/bin/fish")
    words = fish_words(cmd_chat._argv("/opt/claude/bin/claude", "save it to C:\\patterns\\", None, {"SHELL": "/opt/fish/bin/fish"})[3])
    assert words[words.index("-p") + 1] == "save it to C:\\patterns\\"
    assert words[words.index("--output-format") + 1] == "stream-json"


@pytest.mark.skipif(sys.platform.startswith("win"), reason="runs the command line through a POSIX shell")
def test_a_chat_message_with_quotes_and_backslashes_arrives_unchanged_through_a_posix_login_shell(tmp_path):
    from app.services import agent_lookup

    message = "2\" longer & it's C:\\x\\ $HOME `date`"
    printer = tmp_path / "printer.py"
    printer.write_text("import json, sys\nprint(json.dumps(sys.argv[1:]))\n", encoding="utf-8")
    env = {"SHELL": "/bin/sh", "PATH": "/usr/bin:/bin", "HOME": str(tmp_path)}
    out = subprocess.run(agent_lookup.start_argv([sys.executable, str(printer), "-p", message], env), capture_output=True, text=True, env=env, timeout=30)
    assert json.loads(out.stdout.strip().splitlines()[-1]) == ["-p", message]


def test_an_npm_launcher_on_windows_runs_node_with_its_script_without_the_command_interpreter(tmp_path):
    from app.services import agent_lookup

    shim = npm_install(tmp_path)
    argv = agent_lookup.start_argv([str(shim), "-p", INCHES], {"PATH": ""}, WIN)
    script = tmp_path / "node_modules" / "@anthropic-ai" / "claude-code" / "cli.js"
    assert argv == [str(tmp_path / "node.exe"), str(script), "-p", INCHES]


def test_an_npm_launcher_without_node_beside_it_uses_node_from_the_path(tmp_path):
    from app.services import agent_lookup

    (tmp_path / "npm").mkdir()
    shim = npm_install(tmp_path / "npm", node_beside=False)
    nodes = tmp_path / "nodejs"
    nodes.mkdir()
    node = nodes / "node"
    node.write_text("#!/bin/sh\n", encoding="utf-8")
    node.chmod(0o755)
    argv = agent_lookup.start_argv([str(shim), "--version"], {"PATH": str(nodes)}, WIN)
    assert argv[0] == str(node) and argv[1].endswith("cli.js") and argv[2:] == ["--version"]


def test_a_pnpm_launcher_that_sets_node_path_runs_node_with_its_script(tmp_path):
    from app.services import agent_lookup

    shim = tmp_path / "claude.CMD"
    shim.write_text(PNPM_SHIM, encoding="utf-8")
    script = tmp_path / "global" / "5" / "node_modules" / "@anthropic-ai" / "claude-code" / "cli.js"
    script.parent.mkdir(parents=True)
    script.write_text("", encoding="utf-8")
    (tmp_path / "node.exe").write_bytes(b"")
    assert agent_lookup.start_argv([str(shim), "-p", INCHES], {"PATH": ""}, WIN) == [str(tmp_path / "node.exe"), str(script), "-p", INCHES]


def test_an_npm_launcher_for_a_native_program_runs_that_program_directly(tmp_path):
    from app.services import agent_lookup

    shim = tmp_path / "tool.cmd"
    shim.write_text(EXE_SHIM, encoding="utf-8")
    exe = tmp_path / "node_modules" / "tool" / "bin" / "tool.exe"
    exe.parent.mkdir(parents=True)
    exe.write_bytes(b"")
    assert agent_lookup.start_argv([str(shim), "a & b"], {}, WIN) == [str(exe), "a & b"]


def test_a_launcher_that_sets_its_own_variables_goes_through_the_command_interpreter(tmp_path):
    from app.services import agent_lookup

    (tmp_path / "App.exe").write_bytes(b"")
    shim = tmp_path / "agy.cmd"
    shim.write_text('@echo off\r\nset ELECTRON_RUN_AS_NODE=1\r\n"%~dp0\\App.exe" %*\r\n', encoding="utf-8")
    argv = agent_lookup.start_argv([str(shim), "hello"], {"COMSPEC": "C:\\Windows\\system32\\cmd.exe"}, WIN)
    assert argv == ["C:\\Windows\\system32\\cmd.exe", "/c", str(shim), "hello"]


@pytest.mark.parametrize("word", [INCHES, "a&b", "50% wider", "line one\nline two", "tab\there", "pipe|it", "x^y", "(hem)", "bell\x07", "del\x7f", "wow!", 'say "hi"', "nul\x00", "esc\x1b",
                                  "hem (front) <2 cm>", json.dumps({"mcpServers": {"formfabric": {"type": "http", "url": "http://127.0.0.1:8291/api/mcp"}}})])
def test_a_plain_batch_file_refuses_text_the_command_interpreter_would_change(tmp_path, word):
    from app.services import agent_lookup

    bat = tmp_path / "claude.bat"
    bat.write_text("@echo off\r\nC:\\tools\\claude.exe %*\r\n", encoding="utf-8")
    with pytest.raises(agent_lookup.CommandLineRefused, match="standard input or a file") as refused:
        agent_lookup.start_argv([str(bat), "-p", word], {"COMSPEC": "cmd.exe"}, WIN)
    assert isinstance(refused.value, OSError)


@pytest.mark.parametrize("word", ["plain", "add a pocket and a belt", "C:\\patterns\\hem.ffbrc", "--version"])
def test_a_plain_batch_file_takes_words_without_special_characters_through_the_command_interpreter(tmp_path, word):
    from app.services import agent_lookup

    bat = tmp_path / "claude.bat"
    bat.write_text("@echo off\r\nC:\\tools\\claude.exe %*\r\n", encoding="utf-8")
    argv = agent_lookup.start_argv([str(bat), "-p", word], {"COMSPEC": "cmd.exe"}, WIN)
    assert argv == ["cmd.exe", "/c", str(bat), "-p", word]


def test_an_npm_launcher_takes_special_characters_because_it_skips_the_command_interpreter(tmp_path):
    from app.services import agent_lookup

    shim = npm_install(tmp_path)
    word = 'say "hi" & 50% (wow)! ^ | < >'
    argv = agent_lookup.start_argv([str(shim), "-p", word], {"PATH": "", "COMSPEC": "cmd.exe"}, WIN)
    assert "cmd.exe" not in argv and argv[-2:] == ["-p", word]


@pytest.mark.parametrize("ending", [".", " .", ". ", "..", ".CMD.", "::$DATA"])
def test_a_batch_file_named_with_trailing_dots_spaces_or_a_stream_name_is_still_read_as_a_batch_file(tmp_path, ending):
    from app.services import agent_lookup

    bat = tmp_path / "claude.cmd"
    bat.write_text("@echo off\r\nC:\\tools\\claude.exe %*\r\n", encoding="utf-8")
    name = str(bat)[:-4] + ending if ending.startswith(".CMD") else str(bat) + ending
    with pytest.raises(agent_lookup.CommandLineRefused):
        agent_lookup.start_argv([name, "-p", INCHES], {}, WIN)
    assert agent_lookup.start_argv([name, "-p", "plain"], {"COMSPEC": "cmd.exe"}, WIN)[:2] == ["cmd.exe", "/c"]


def test_a_batch_file_path_the_interpreter_would_unquote_is_refused():
    from app.services import agent_lookup

    with pytest.raises(agent_lookup.CommandLineRefused, match="path of this program"):
        agent_lookup.start_argv([BRACKETED, "--version"], {}, WIN)
    spaced = "C:\\Program Files\\tools\\claude.cmd"
    assert agent_lookup.start_argv([spaced, "--version"], {"COMSPEC": "cmd.exe"}, WIN) == ["cmd.exe", "/c", spaced, "--version"]
    short = agent_lookup.short_name(spaced)
    for words in ([spaced, "-p", "two words"], [spaced, ""]):
        if short == spaced:
            with pytest.raises(agent_lookup.CommandLineRefused):
                agent_lookup.start_argv(words, {}, WIN)
        else:
            assert agent_lookup.start_argv(words, {}, WIN) == ["cmd.exe", "/c", short, *words[1:]]
    with pytest.raises(agent_lookup.CommandLineRefused):
        agent_lookup.start_argv(["C:\\Users\\a@b c\\claude.cmd"], {}, WIN)


def test_a_program_the_command_interpreter_cannot_start_is_reported_as_found_but_not_starting(tmp_path):
    from app.services import agent_lookup

    folder = tmp_path / "Program Files (x86)"
    folder.mkdir()
    bat = folder / "claude.bat"
    bat.write_text("@echo off\r\n", encoding="utf-8")
    found = agent_lookup.check(agent_lookup.Found("claude", "Claude Code", str(bat), "setting", "runs"), {}, fresh=True, platform=WIN)
    assert found.state == "broken" and "standard input or a file" in found.error


def test_opening_claude_code_from_a_launcher_the_interpreter_would_change_answers_with_the_refusal(client, monkeypatch):
    from app.services import agent_lookup, agents, claude_code

    monkeypatch.setattr(agent_lookup, "windows", lambda platform=None: True)
    monkeypatch.setattr(claude_code, "info", lambda fresh=False: {"installed": True, "path": BRACKETED})
    issued = set(agents.TAB_TOKENS)
    res = client.post("/api/commands/claudecode.open", json={"prompt": INCHES})
    assert res.status_code == 400 and "standard input or a file" in res.json()["error"]
    assert agents.TAB_TOKENS == issued


def test_opening_an_agent_tab_from_a_launcher_the_interpreter_would_change_answers_with_the_refusal_and_keeps_no_key(client, monkeypatch):
    from app.services import agent_lookup, agents, claude_code

    monkeypatch.setattr(agent_lookup, "windows", lambda platform=None: True)
    monkeypatch.setattr(claude_code, "located", lambda program="claude", fresh=False: agent_lookup.Found(program, "Codex", BRACKETED, "setting", "runs"))
    issued = set(agents.TAB_TOKENS)
    res = client.post("/api/commands/terminal.agent", json={"kind": "codex"})
    assert res.status_code == 400 and "standard input or a file" in res.json()["error"]
    assert agents.TAB_TOKENS == issued
