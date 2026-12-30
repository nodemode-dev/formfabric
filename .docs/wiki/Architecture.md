# Architecture

One garment document lives in the Rust engine. The window, the MCP server, the Python API and plugins all change it through the same command registry in `native/crates/ffb-commands`, so a command added there is at once a menu row, a palette entry, a shortcut, an MCP tool and a Python call. A Python and FastAPI service on 127.0.0.1 hosts the engine as a Python module (`ffb_engine`, built from `native/crates/ffb-py`) and serves the window; the window is vanilla TypeScript and Vite; a Tauri 2 shell wraps both for the desktop; an Android shell runs the same service and engine inside the app through Chaquopy. A WebAssembly build of the engine (`native/crates/ffb-wasm`) previews in the page when no native engine is attached.

## The parts

| Part | Source | Responsibility |
| --- | --- | --- |
| Engine crates | `native/crates/` | 16 crates: model (`ffb-core`, `ffb-pattern`, `ffb-fabric`, `ffb-mesh`), physics (`ffb-sim`, `ffb-neural`, `ffb-gpu`), bodies and animation (`ffb-body`, `ffb-shape` over form3d's `frg-body`, `ffb-anim`), files (`ffb-io`, `ffb-remesh`), streaming (`ffb-stream`), and the bindings `ffb-py` and `ffb-wasm` |
| Command registry | `native/crates/ffb-commands/src/` | one module per command group; `hooks.rs` runs each group's after-change hook in a fixed order |
| Service | `backend/app/` | FastAPI: `backend/app/routers/` (commands, engine, events, mcp, plugins, providers, recovery, library, models, assist, system, terminal socket), `backend/app/services/` (engine dispatch, autosave, recovery journal, scripting, agents, MCP tools, the dock's programs, providers), `backend/app/core/` (config, guards, keys, seal) |
| Service entries | `backend/formfabric_engine.py`, `backend/app/mcp_stdio.py`, `backend/formfabric_android.py` | the frozen engine's entry; MCP on stdio; the Android entry |
| Window | `frontend/src/` | `frontend/src/shell/` (menus, layouts, Home, recovery, key hints, settings file, titlebar), `frontend/src/ui/` (commands, shortcuts, Preferences, themes, languages, providers, Termux), `frontend/src/workspace/` (pattern view, 3D view, inspector, fabric, body, drape, animation, output, library, trims, assistant), `frontend/src/engine/` (service and stream clients, the wasm engine), `frontend/src/agent/`, `frontend/src/dock/` |
| Python package | `python/formfabric/` | the standard-library `formfabric` package; `python/formfabric/catalogue.json` (a snapshot of the registry); `python/formfabric/assist/` (the assistant) |
| Assistant without install | `manual-cmd/` | plain-Python entry points to the assistant |
| Desktop shell | `src-tauri/` | Tauri 2: the frozen service as a sidecar, the titlebar, the macOS menu bar ([[Building-Desktop-Apps]]) |
| Android shell | `android/` | Kotlin and Chaquopy ([[Android]]) |
| Agent kit | `.claude/skills/`, `.agents/skills/`, `agents/manifest.json`, `.mcp.json`, `.codex/config.toml`, `.cursor/mcp.json` | skills and MCP registration ([[Agents-and-MCP]]) |
| Scripts | `setup/`, `formfabric`, `formfabric.bat`, `build_app` | everything behind the launcher |
| Integration drafts | `docs/integration/` | registry, catalogue and product entries, GoF and Live Link drafts |

## Top-level folders

| Folder | What it is |
| --- | --- |
| `native/` | the Rust workspace and its `Cargo.lock` |
| `backend/` | the service, its requirements (`requirements.txt`, `requirements_desktop.txt`, `requirements_android.txt` and the macOS lists), plugins and tests |
| `frontend/` | the window |
| `python/` | the Python package |
| `src-tauri/` | the desktop shell, with its own `Cargo.lock` |
| `android/` | the Android app |
| `setup/` | install, boot, engine builds, freeze, version and language checks, notices, the agent kit, the Android build |
| `manual-cmd/` | the assistant with no install |
| `assets/` | icons and bodies |
| `docs/` | `docs/TESTING.md`, images, integration drafts |
| `agents/` | the agent manifest |

## How a command flows

1. A menu row, a shortcut, the palette, an MCP tool, `ffb.call` in a plugin or `formfabric` in Python names a command by id (`pattern.rectangle`) with its arguments.
2. The service checks the caller's key (window key, a dock tab's key, or the agent key); a change from an outside agent waits for the person's consent in the window.
3. The service passes the call to the engine module; the registry validates the arguments against the command's schema and runs it as one undo step.
4. `hooks.rs` runs the after-change hooks in order (pattern tools, generate, sew, tissue, body, grade, place, trim, edit3d, the carried drape, mesh, sim, anim, output, remesh, viz, link, formshot, component), so derived state follows. The carried drape comes before mesh: a panel whose outline changed is sent to the window in its draped shape and never flat. The generate hook comes before sew so a redrafted skirt's seams are pruned and recounted in the same change.
5. The autosave journal records the mutating command; events stream to the window, which redraws what changed.

## Contract

- `native/crates/ffb-commands` is the only place a command is declared. After adding or changing one: `./formfabric engine build`, `./formfabric agents sync`, and refresh `python/formfabric/catalogue.json` with `./formfabric py -m formfabric snapshot`.
- A new command group registers its module, its `COMMANDS` and its hook in `lib.rs` and `hooks.rs`.
- The wasm build stays free of rayon and threads.
- A new interface string lands in every table under `frontend/src/ui/i18n/` in the same change.

## Related

[[Getting-Started]] · [[Agents-and-MCP]] · [[Building-Desktop-Apps]] · [[Android]]
