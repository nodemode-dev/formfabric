"""Model provider keys through the family's shared store (app/core/form_secrets.py, CONTRACTS.md C5).

start() runs once when the engine starts, before any key is read. It configures the store and moves
each key an earlier 0.48 build kept in the keychain under its own service name into the store, removing
the old entry only after migrate_plain returned. A key that cannot be moved stays where it was and is
reported on read, never treated as absent. The earlier build's provider-keys.sealed file is not read
and never deleted; while it is there the window says so beside every provider without a key.
"""

from app.core import config, form_secrets, key_index

APP_ID = "formfabric"
OLD_SERVICE = "FormFabric model providers"
OLD_FILE = "provider-keys.sealed"
OLD_FILE_NOTE = ("An earlier FormFabric 0.48 test build kept provider keys in provider-keys.sealed in the data folder, in a form "
                 "this version does not read. The file was kept as it is; enter the key again.")
SecretsError = form_secrets.SecretsError
_failed: dict[str, str] = {}


def migrate(names: list[str]) -> None:
    _failed.clear()
    if config.is_android():
        return
    ring = form_secrets._keychain()
    if ring is None:
        return
    for name in names:
        try:
            old = ring.get_password(OLD_SERVICE, name)
        except Exception as err:
            _failed[name] = f"the system keychain did not answer for the earlier entry of {name!r} ({type(err).__name__})"
            continue
        if not old:
            continue
        try:
            form_secrets.migrate_plain(name, old)
            key_index.get(name)
            ring.delete_password(OLD_SERVICE, name)
        except SecretsError as err:
            _failed[name] = str(err)
        except Exception:
            pass


def start(names: list[str], android_key=None) -> None:
    form_secrets.configure(APP_ID, config.data_dir(), android_key=android_key)
    key_index._held.clear()
    key_index._asked["once"] = False
    migrate(names)


def get(name: str) -> str | None:
    value = key_index.get(name)
    if value is None and name in _failed:
        raise SecretsError(_failed[name])
    return value


def summary(name: str) -> tuple[bool, str]:
    present, last4 = key_index.summary(name)
    if not present and name in _failed:
        raise SecretsError(_failed[name])
    return present, last4


def put(name: str, value: str) -> None:
    if value:
        key_index.put(name, value)
    else:
        key_index.delete(name)
    _failed.pop(name, None)


def kept() -> str:
    return "keychain" if not config.is_android() and key_index.store() == "system" else "file"


def note() -> str | None:
    return OLD_FILE_NOTE if (config.data_dir() / OLD_FILE).exists() else None
