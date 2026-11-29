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
EXE_SHIM = "@ECHO off\r\n\"%~dp0%\\node_modules\\tool\\bin\\tool.exe\"   %*\r\n"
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
    script = tmp_path.resolve() / "node_modules" / "@anthropic-ai" / "claude-code" / "cli.js"
    assert argv == [str(tmp_path.resolve() / "node.exe"), str(script), "-p", INCHES]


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


def test_an_npm_launcher_for_a_native_program_runs_that_program_directly(tmp_path):
    from app.services import agent_lookup

    shim = tmp_path / "tool.cmd"
    shim.write_text(EXE_SHIM, encoding="utf-8")
    exe = tmp_path / "node_modules" / "tool" / "bin" / "tool.exe"
    exe.parent.mkdir(parents=True)
    exe.write_bytes(b"")
    assert agent_lookup.start_argv([str(shim), "a & b"], {}, WIN) == [str(exe.resolve()), "a & b"]


def test_a_launcher_whose_target_is_outside_its_folder_goes_through_the_command_interpreter(tmp_path):
    from app.services import agent_lookup

    inside = tmp_path / "bin"
    inside.mkdir()
    (tmp_path / "other.exe").write_bytes(b"")
    shim = inside / "tool.cmd"
    shim.write_text('"%~dp0%\\..\\other.exe" %*\r\n', encoding="utf-8")
    argv = agent_lookup.start_argv([str(shim), "hello"], {"COMSPEC": "C:\\Windows\\system32\\cmd.exe"}, WIN)
    assert argv[0] == "C:\\Windows\\system32\\cmd.exe" and argv[-2:] == [str(shim), "hello"]


@pytest.mark.parametrize("word", [INCHES, "a&b", "50% wider", "line one\nline two", "tab\there", "pipe|it", "x^y", "(hem)", "bell\x07", "del\x7f", "wow!", 'say "hi"', "nul\x00", "esc\x1b"])
def test_a_plain_batch_file_refuses_text_the_command_interpreter_would_change(tmp_path, word):
    from app.services import agent_lookup

    bat = tmp_path / "claude.bat"
    bat.write_text("@echo off\r\nC:\\tools\\claude.exe %*\r\n", encoding="utf-8")
    with pytest.raises(ValueError, match="command interpreter"):
        agent_lookup.start_argv([str(bat), "-p", word], {}, WIN)


@pytest.mark.parametrize("word", ["add a pocket & a belt", "hem (front) <2 cm>", json.dumps({"mcpServers": {"formfabric": {"type": "http", "url": "http://127.0.0.1:8291/api/mcp"}}}), "nospace&x", "a!b"])
def test_a_plain_batch_file_refuses_special_characters_even_where_quoting_would_cover_them(tmp_path, word):
    from app.services import agent_lookup

    bat = tmp_path / "claude.bat"
    bat.write_text("@echo off\r\nC:\\tools\\claude.exe %*\r\n", encoding="utf-8")
    with pytest.raises(ValueError, match="standard input or a file"):
        agent_lookup.start_argv([str(bat), "-p", word], {"COMSPEC": "cmd.exe"}, WIN)


@pytest.mark.parametrize("word", ["plain", "add a pocket and a belt", "C:\\patterns\\hem.ffbrc", "--version"])
def test_a_plain_batch_file_takes_words_without_special_characters_through_the_command_interpreter(tmp_path, word):
    from app.services import agent_lookup

    bat = tmp_path / "claude.bat"
    bat.write_text("@echo off\r\nC:\\tools\\claude.exe %*\r\n", encoding="utf-8")
    argv = agent_lookup.start_argv([str(bat), "-p", word], {"COMSPEC": "cmd.exe"}, WIN)
    assert argv == ["cmd.exe", "/v:off", "/c", str(bat), "-p", word]


def test_an_npm_launcher_takes_special_characters_because_it_skips_the_command_interpreter(tmp_path):
    from app.services import agent_lookup

    shim = npm_install(tmp_path)
    word = 'say "hi" & 50% (wow)! ^ | < >'
    argv = agent_lookup.start_argv([str(shim), "-p", word], {"PATH": "", "COMSPEC": "cmd.exe"}, WIN)
    assert "cmd.exe" not in argv and argv[-2:] == ["-p", word]


@pytest.mark.parametrize("ending", [".", " .", ". ", "..", ".CMD."])
def test_a_batch_file_named_with_trailing_dots_or_spaces_is_still_read_as_a_batch_file(tmp_path, ending):
    from app.services import agent_lookup

    bat = tmp_path / "claude.cmd"
    bat.write_text("@echo off\r\nC:\\tools\\claude.exe %*\r\n", encoding="utf-8")
    name = str(bat)[:-4] + ending if ending.startswith(".CMD") else str(bat) + ending
    with pytest.raises(ValueError, match="command interpreter"):
        agent_lookup.start_argv([name, "-p", INCHES], {}, WIN)
    assert agent_lookup.start_argv([name, "-p", "plain"], {"COMSPEC": "cmd.exe"}, WIN)[:3] == ["cmd.exe", "/v:off", "/c"]


def test_a_batch_file_under_a_folder_name_with_brackets_is_refused_because_the_interpreter_drops_the_quotes():
    from app.services import agent_lookup

    assert agent_lookup.cmd_refusal(["C:\\Program Files (x86)\\tools\\claude.cmd", "--version"]) is not None
    assert agent_lookup.cmd_refusal(["C:\\Program Files\\tools\\claude.cmd", "--version"]) is None


def test_a_program_the_command_interpreter_cannot_start_is_reported_as_found_but_not_starting(tmp_path):
    from app.services import agent_lookup

    folder = tmp_path / "Program Files (x86)"
    folder.mkdir()
    bat = folder / "claude.bat"
    bat.write_text("@echo off\r\n", encoding="utf-8")
    found = agent_lookup.check(agent_lookup.Found("claude", "Claude Code", str(bat), "setting", "runs"), {}, fresh=True, platform=WIN)
    assert found.state == "broken" and "command interpreter" in found.error
