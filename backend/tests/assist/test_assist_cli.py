import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[3]
MANUAL = REPO / "manual-cmd"
sys.path.insert(0, str(REPO / "python"))

from formfabric.assist import call  # noqa: E402


def run(args, stdin="", cwd=None):
    env = {k: v for k, v in os.environ.items() if k != "PYTHONPATH"}
    return subprocess.run([sys.executable, *args], input=stdin, capture_output=True, text=True, encoding="utf-8", cwd=str(cwd or REPO), env=env, timeout=60)


def test_manual_cmd_main_with_arguments_prints_the_same_json_as_the_tool(tmp_path):
    done = run([str(MANUAL / "main.py"), "--json", "fabric", "wedding", "guest"], cwd=tmp_path)
    assert done.returncode == 0, done.stderr
    assert json.loads(done.stdout) == call("assist_fabric", {"text": "wedding guest"})


def test_manual_cmd_menu_lists_what_it_knows_and_quits(tmp_path):
    done = run([str(MANUAL / "main.py")], stdin="6\nq\n", cwd=tmp_path)
    assert done.returncode == 0, done.stderr
    assert "Garments (52)" in done.stdout
    assert "Thanks for using the formfabric assistant." in done.stdout


def test_the_size_predictor_script_asks_its_questions_when_given_no_arguments(tmp_path):
    answers = "women_tops\ncm\n165\n92\n74\n100\nregular\n"
    done = run([str(MANUAL / "size_predictor.py")], stdin=answers, cwd=tmp_path)
    assert done.returncode == 0, done.stderr
    assert "Your size: M" in done.stdout


def test_the_text_to_pattern_script_turns_a_sentence_into_a_plan(tmp_path):
    done = run([str(MANUAL / "text_to_pattern.py"), "make", "a", "hoodie", "--json"], cwd=tmp_path)
    assert done.returncode == 0, done.stderr
    assert json.loads(done.stdout)["garment"] == "hoodie"


def test_a_bad_measurement_exits_with_1_and_says_why():
    done = run([str(MANUAL / "size_predictor.py"), "--chest", "900"])
    assert done.returncode == 1
    assert "chest must be within" in done.stderr


def test_python_m_formfabric_assist_answers_like_the_scripts():
    env = dict(os.environ, PYTHONPATH=str(REPO / "python"))
    done = subprocess.run([sys.executable, "-m", "formfabric", "assist", "--json", "yardage", "circle", "skirt", "--fabric-width", "150"], capture_output=True, text=True, encoding="utf-8", cwd=str(REPO), env=env, timeout=60)
    assert done.returncode == 0, done.stderr
    assert json.loads(done.stdout) == call("assist_yardage", {"garment": "circle skirt", "fabric_width": 150})


@pytest.mark.skipif(os.name == "nt", reason="the bash launcher is tested where bash runs it; formfabric.bat covers Windows")
def test_the_launcher_verb_answers_with_python3_alone():
    done = subprocess.run([str(REPO / "formfabric"), "assist", "--json", "chart", "--category", "kids", "--system", "US"], capture_output=True, text=True, encoding="utf-8", cwd=str(REPO), timeout=60)
    assert done.returncode == 0, done.stderr
    rows = json.loads(done.stdout)["rows"]
    assert [r["label"] for r in rows[:3]] == ["2T", "3T", "4"]
