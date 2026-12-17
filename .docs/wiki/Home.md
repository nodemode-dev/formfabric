# formfabric wiki

formfabric is the form family's garment app: draft sewing patterns in 2D, sew them, drape them on bodies with a cloth simulation, edit and animate the result, and export it. Every action is one command in the Rust engine registry (`native/crates/ffb-commands`), so the window, the MCP server, the Python API and the plugins all drive the same document.

**Current version:** v0.48.2 (the root `VERSION` file) · **Stack:** Rust engine, vanilla TypeScript and Vite window, Python and FastAPI service, Tauri 2 desktop shell, Kotlin with Chaquopy (Android shell) · **Platforms:** macOS, Windows, Linux, web (browser, from a checkout), Android (in testing) · 262 engine commands in the catalogue snapshot (`python/formfabric/catalogue.json`; the README still says 255) · team: nodemode-ai.

## Status at a glance

| Area | State | Note |
| --- | --- | --- |
| Pattern drafting, DXF-AAMA exchange | stable | exercised by scripted scenarios and round trips |
| Sewing, bodies, placement | stable | seam spans do not follow dart, slash or offset edits |
| Fabrics | stable | 8 of 15 presets are provisional until measured data is found |
| Draping, CPU | in testing | drapes sewn samples without penetration; speed misses its targets |
| Draping, GPU | experimental | opt-in, block descent only, no self contact, never run on a real GPU here |
| 3D editing, trims | stable | Refit ends 0.0 mm inside on the drafted samples; Skive and FBX trims landed in v0.22.0 and v0.21.0 |
| Animation | in testing | cache layers, auto key and pin keys landed; walks can show cloth crossing itself; FBX motion untried in the app |
| Export, UV, remesh | stable | checked in Blender 5.2; Alembic is written by our own Ogawa writer and awaits an owner check in Blender; weld, topology drawing and the extra bake maps landed |
| Visualization and capture | stable | high triangle counts need a real GPU to judge |
| Library, snapshots, Components, recovery | in testing | built in Phase 16, checked by scripts and a kill test |
| Python API, MCP, plugins | stable | every catalogue command reachable through both backends |
| Live Link to Unreal | untested | written and checked as files only; never run against Unreal |
| Desktop builds | released | built and released for macOS, Windows and Linux; `./build_app --dry-run` checks the compile contract |
| Own titlebar (Linux, Windows), macOS menu bar | released, unchecked | v0.48.0 says the titlebar was checked on no Linux or Windows desktop and the menu bar on no Mac |
| Model Assistant, providers | released | off by default |
| Android (Android 14 or later, arm64) | **in testing** | formcompiler's experimental Android job builds it and the release index lists `formfabric-0.48.1-android-arm64.apk`; not run on a device. Saves go through ACTION_CREATE_DOCUMENT; the GPU solver, the terminal, Cursor and Antigravity stay on the desktop ([[Android]]) |
| Preferences marked "Not available yet" | not built | Performance, History & Cache, Viewport and several other rows are shown disabled ([[Manual-Settings-and-Shortcuts]]) |

`CHANGELOG.md` lists what each release delivered and what it left open.

## Where to go

- Using the app: [[User-Manual]], [[Manual-Home-and-Files]], [[Manual-Pattern]], [[Manual-Sew-and-Trims]], [[Manual-Drape-Body-and-Fabric]], [[Manual-Animate-and-Output]], [[Manual-Library-and-Assistants]], [[Manual-Settings-and-Shortcuts]], [[Manual-Android-and-Touch]]
- Start: [[Getting-Started]], [[Architecture]]
- Making the garment: [[Pattern-Drafting]], [[Sewing]], [[Bodies-and-Placement]], [[Fabrics]], [[Trims]], [[Assistant]]
- Simulating: [[Draping-and-the-Solver]], [[Models]], [[3D-Editing]], [[Animation]]
- Output: [[Export-and-UV]], [[Visualization-and-Capture]], [[Rendering-in-FormShot]]
- Workspace: [[Library-Snapshots-and-Components]], [[Recovery]]
- Automation: [[Agents-and-MCP]], [[Python-API-and-Plugins]]
- Platforms: [[Building-Desktop-Apps]], [[Android]]
- Operations: [[Development-Workflow]], [[Releasing]]
- Problems: [[Troubleshooting]]

## Editing and publishing this wiki

The source of truth is `.docs/wiki/` in the code repository, changed through a pull request like code. The GitHub wiki is only a publishing target. `.github/workflows/wiki.yml` publishes the folder on every push to `main` that touches it, and can be run by hand. The GitHub wiki must have one page created by hand once before the first publish; until then the workflow stops and says so. To publish by hand, clone `https://github.com/nodemode-dev/formfabric.wiki.git`, copy the contents of `.docs/wiki/` into it, commit and push. Do not edit pages in the GitHub web UI; the next publish overwrites them. When a command, setting or screen changes, update its page in the same pull request.

Writing rules for these pages: full words, real paths and real command names (the names in the generated skill reference `.claude/skills/formfabric-modeling/SKILL.md`), no emoji, no U+2014 em dash (use the interpunct `·`, a comma, a colon or parentheses), versions written `v1.2.3` with dots, and times in US Eastern.
