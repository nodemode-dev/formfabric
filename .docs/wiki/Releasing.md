# Releasing

formfabric builds nothing for release in its own repository. formcompiler (nodemode-dev/formcompiler) builds, signs and drafts every release from its registry entry for formfabric, and its publishing pipeline feeds the download store and the download index at formai.tools. This repository's job is to land a version bump on main with CI green. How the desktop app is put together is on [[Building-Desktop-Apps]].

## The release flow

1. **The work** lands on main through pull requests, each merged with a merge commit ([[Development-Workflow]]).
2. **The release commit** is the last of a series: `chore(release): X.Y.Z`. It changes every version site (below) and adds the release's section to `CHANGELOG.md`. `python3 setup/version.py check` must pass.
3. **The pull request.** The owner's `fpush` (or `formpr`) signs the commits, opens the pull request and merges it with a merge commit when CI passes.
4. **The build.** The owner runs `formai-build`, which creates or moves `compile_vX.Y.Z` to main's head and starts formcompiler. Nobody pushes a `compile_v*` branch by hand. CI runs on `compile_v*` too.
5. **The gate.** formcompiler checks the version against `src-tauri/tauri.conf.json` and that `ci.yml` passed on that exact commit.
6. **The builds.** formcompiler's entry is in `contract` mode: on each runner it runs `./formfabric install`, `./formfabric install-desktop` and `./formfabric desktop build` (on Windows through `formfabric.bat`). Targets: macOS arm64 and x64, Linux x64, Windows x64. The experimental Android extra runs `setup/build_android "$FORMCOMPILER_VERSION"` ([[Android]]); its failure does not block the release.
7. **Publish.** formcompiler drafts the release `formfabric-vX.Y.Z` on its release page; the owner reviews and publishes it.

formcompiler holds the Apple and Windows signing identities, the updater key and the Android release key (`FORMAI_ANDROID_*`); none of them live here.

## Version sites

The v0.48.2 release commit (`git show --stat acba7b2`) changed these; `setup/version.py` checks them:

| File | What changes |
| --- | --- |
| `VERSION` | the root version file formcompiler's contract reads |
| `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` | the shell |
| `native/Cargo.toml`, `native/Cargo.lock` | the engine workspace and its crates |
| `backend/app/__init__.py` | the service |
| `frontend/package.json`, `frontend/package-lock.json`, `frontend/src/version.ts` | the window |
| `python/formfabric/__init__.py`, `python/pyproject.toml` | the Python package |
| `backend/requirements_android.txt` | the `ffb-py==` pin; the Android build makes the engine wheel at the release version and then installs this pin (v0.49.0 shipped it at 0.48.2 and the Android build failed; checked since v0.49.1) |
| `README.md` | the version badge and the `Status: Live - vX.Y.Z` badge |
| `CHANGELOG.md` | the release's section, headed `## vX.Y.Z · YYYY-MM-DD` |

That release also changed a test that names the version (`backend/tests/commands/test_mcp_protocol.py`), the version line of `backend/HASHOUT_LOG.md` and `frontend/HASHOUT_LOG.md`, and the version in the modeling skill (`.claude/skills/formfabric-modeling/SKILL.md` and its `.agents` mirror); check `git show --stat` of the last release for anything else that moved.

## The CHANGELOG

Newest first. Each section opens with one sentence, then New, Changed, Fixed and Known lines written for the person using the app. Known lines say plainly what was not checked (v0.48.0: the Android app was not built or run on a device; the new titlebar was checked on no Linux or Windows desktop).

## Related

[[Development-Workflow]] · [[Building-Desktop-Apps]] · [[Android]]
