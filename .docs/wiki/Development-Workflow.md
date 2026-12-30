# Development Workflow

How changes are made to formfabric: the rules in `CLAUDE.md`, the checks CI runs, and how a change gets to main. The branch model is in `.docs/BRANCHING.md`; releases are on [[Releasing]]; testing rules are in `docs/TESTING.md`.

## Conventions

| Rule | What it means |
| --- | --- |
| One registry | `native/crates/ffb-commands` is the only place a command is declared; menus, palette, shortcuts, Exact Input dialogs, MCP and the skill all read its catalogue |
| Surgical edits | a new file is written whole; an existing one changes only by a one-region hand edit after a fresh read. No `sed`, scripted string replacement, heredoc or `git apply` |
| HASHOUT logs | `frontend/HASHOUT_LOG.md`, `backend/HASHOUT_LOG.md`, `native/HASHOUT_LOG.md`, `setup/HASHOUT_LOG.md`, `android/HASHOUT_LOG.md`: read before editing that side, add to it in the same change |
| Near-zero comments | the reasons live in the logs |
| Tokens | every `z-index` from a `--z-*` token in `frontend/src/styles/tokens.css`; Vite binds localhost only; no icon libraries |
| Languages | a new interface string lands in every table under `frontend/src/ui/i18n/` in the same change; a new command, field or choice of the engine lands in the tables that `WITH_ENGINE_WORDS` in `setup/i18n.py` names (German so far) |
| No emoji, no em dash in Markdown | anywhere; `README.md` uses the house compression style, every other Markdown file full words |
| Versions | `vX.Y.Z` with dots; bumps, the CHANGELOG and the HASHOUT current lines belong to the release lead; a feature change leaves the version sites alone |
| Commits | nodemode-ai's own work as `nodemode-ai <mackin@nodemode.ai>`; a contributor, and any chat or agent working for one, under the contributor's own name and GitHub email. Nobody else's commits are re-authored, re-signed, squashed or rebased; no attribution trailers, except a `Co-authored-by:` naming a real person whose own work the commit uses |
| Licences | MIT, Apache-2.0, BSD, ISC, Zlib, OFL, Unicode or MPL-2.0 (file level); no GPL, LGPL or AGPL linked or copied; every new dependency in `NOTICE.md` in the same change |
| Tests | added when the owner asks; a change in behaviour updates its tests in the same pull request |
| formcompiler and formportal | GPL-3.0; met through contracts only, never by copying their code |

## Checks before a pull request

```bash
./formfabric engine build            # the engine and the Python module
./formfabric engine check            # cargo check and clippy over the workspace
./formfabric engine wasm             # the preview engine
./formfabric agents sync --check     # the skill reference matches the catalogue
cd frontend && npm run build         # type-check and build the window
python3 setup/i18n.py check          # every language table complete, German with the engine's words
python3 setup/version.py check       # one version across every site and the CHANGELOG heading
./build_app --dry-run                # the compile contract
./formfabric test                    # unit (vitest) and engine (pytest)
```

## What CI checks

`.github/workflows/ci.yml` runs on pushes to main and `compile_v*`, and on pull requests.

| Job | Steps |
| --- | --- |
| checks | `python3 setup/version.py check`, `python3 setup/i18n.py check` |
| frontend | `npm ci`, `npm run build` |
| engine | the pinned Rust toolchain, `./formfabric engine check`, `./formfabric engine wasm` |
| backend | the window bundle where the freeze puts it, the service venv with the engine module, `formfabric_engine.py --selfcheck`, `./formfabric agents sync --check`, `./formfabric agents check`, the agent file, consent and key tests |
| test | `./formfabric test unit`, `./formfabric test engine`, `setup/notices.py --check` |
| scripts | shell syntax, Python byte-compiles |
| desktop-shell | Tauri's system packages and the shell compiled |

`.github/workflows/wiki.yml` publishes `.docs/wiki` when it changes on main.

## A change, start to finish

1. Branch from main: `feat/<topic>`, `fix/<topic>`, `docs/<topic>` or `chore/<topic>`.
2. Make the change by hand; add the HASHOUT line; update the wiki page it touches in the same pull request.
3. Run the checks above that apply.
4. Commit under your own name and GitHub email (nodemode-ai's own work as nodemode-ai), and open the pull request from your fork. The owner signs and pushes nodemode-ai's work with `fpush` (or `formpr`), which opens its pull request.
5. The pull request merges into main with a merge commit when CI passes. Never squash, never rebase-merge.

## Related

[[Releasing]] · [[Building-Desktop-Apps]] · [[Troubleshooting]]
