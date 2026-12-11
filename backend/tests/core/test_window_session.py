import hashlib
import json
import os

import pytest

CODE = "launcher-code-for-this-run"
PLANTED = hashlib.sha256(b"someone else's key").digest()


@pytest.fixture
def guard(monkeypatch, tmp_path):
    from app.core import config, window_guard

    monkeypatch.setattr(window_guard, "_CLAIM_GIVEN", CODE)
    monkeypatch.setattr(window_guard, "CLAIM_CODE", CODE)
    monkeypatch.setattr(config, "key_stdout", lambda: False)
    monkeypatch.setitem(window_guard.CLAIM, "claimed", True)
    monkeypatch.setitem(window_guard._DIGEST, "key", hashlib.sha256(b"the key this run claimed").digest())
    monkeypatch.setitem(window_guard._SESSION, "path", tmp_path / window_guard.SESSION_FILE)
    return window_guard


def reload_with(guard, tmp_path) -> tuple[bool, bytes]:
    guard.CLAIM["claimed"] = False
    before = guard._DIGEST["key"]
    restored = guard.restore(tmp_path)
    return restored, before


def plant(path, record, mode=0o600):
    path.write_text(json.dumps(record), encoding="utf-8")
    os.chmod(path, mode)


def test_a_reload_restores_the_record_this_run_wrote(guard, tmp_path):
    claimed = guard._DIGEST["key"]
    guard._save()
    guard._DIGEST["key"] = PLANTED
    restored, _ = reload_with(guard, tmp_path)
    assert restored is True and guard._DIGEST["key"] == claimed
    assert CODE not in (tmp_path / guard.SESSION_FILE).read_text() and hashlib.sha256(CODE.encode()).hexdigest() not in (tmp_path / guard.SESSION_FILE).read_text()


def test_the_old_plain_digest_record_is_not_restored(guard, tmp_path):
    plant(tmp_path / guard.SESSION_FILE, {"code": hashlib.sha256(CODE.encode()).hexdigest(), "key": PLANTED.hex()})
    restored, before = reload_with(guard, tmp_path)
    assert restored is False and guard._DIGEST["key"] == before


def test_a_made_up_seal_is_not_restored(guard, tmp_path):
    plant(tmp_path / guard.SESSION_FILE, {"key": PLANTED.hex(), "seal": "00" * 32})
    restored, before = reload_with(guard, tmp_path)
    assert restored is False and guard._DIGEST["key"] == before


def test_a_record_other_users_can_read_is_not_restored(guard, tmp_path):
    guard._save()
    os.chmod(tmp_path / guard.SESSION_FILE, 0o644)
    guard._DIGEST["key"] = PLANTED
    restored, before = reload_with(guard, tmp_path)
    assert restored is False and guard._DIGEST["key"] == before == PLANTED


def test_a_record_behind_a_link_is_not_restored(guard, tmp_path):
    elsewhere = tmp_path / "elsewhere"
    elsewhere.mkdir()
    guard._SESSION["path"] = elsewhere / guard.SESSION_FILE
    guard._save()
    (tmp_path / guard.SESSION_FILE).symlink_to(elsewhere / guard.SESSION_FILE)
    guard._DIGEST["key"] = PLANTED
    restored, before = reload_with(guard, tmp_path)
    assert restored is False and guard._DIGEST["key"] == before == PLANTED


def test_nothing_is_restored_when_the_engine_started_without_a_claim_code(guard, tmp_path, monkeypatch):
    guard._save()
    guard._DIGEST["key"] = PLANTED
    monkeypatch.setattr(guard, "_CLAIM_GIVEN", "")
    restored, before = reload_with(guard, tmp_path)
    assert restored is False and guard._DIGEST["key"] == before == PLANTED
