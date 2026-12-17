# Library and Assistants

The library keeps what you reuse across garments: fabrics, trims and styles, components, poses, motions, placements and whole garments. Snapshots keep states of one garment inside its project. The Assistant answers sizing, fabric and pattern questions with no network; the Model Assistant and outside agents change the garment through FormFabric's own commands. The developer detail is on [[Library-Snapshots-and-Components]], [[Assistant]] and [[Agents-and-MCP]].

## Library, Snapshots and Components

| Window menu row | What it opens |
| --- | --- |
| Library | the user library: Add to Library, Insert from Library, Remove from Library; Library Folders and Set Library Folders choose up to eight folders (the first receives new items) |
| Snapshots | states of this garment kept in its project: Save Snapshot, Restore Snapshot (one undo step), Remove Snapshot |
| Components | modular parts made of real panels and seams with named ports: New Component, Insert Component, Swap Component (checked by port names and lengths), Join Components, Remove Component, Save Component to Library, Sample Components (a modular T-shirt) |
| Object Browser | every object in the garment |

### Steps: reuse a fabric

1. Fabric, Edit Fabric until it drapes as you want.
2. Window, Library, Add to Library.
3. In another garment, Window, Library, Insert from Library.

## The Assistant

Window, Assistant, or the assistant button at the right of the Pattern view bar. Four tabs:

| Tab | What it answers |
| --- | --- |
| Size | what size someone is, from their measurements, in 13 sizing systems |
| Size chart | a size chart |
| Fabric | which fabric suits a use |
| Pattern | how to make one of 52 garments, and **Draft into garment**, which adds one rectangular panel per piece |

It works from tables and arithmetic, needs no engine and no network, and changes nothing until you draft. How much fabric to buy is answered from a terminal (`./formfabric assist yardage`).

## The Model Assistant

1. Preferences, Providers: choose OpenCode, OpenCode Go, Anthropic, OpenAI, xAI, Google, OpenRouter, Ollama, LM Studio or a provider of your own, with its address, model and key. Keys stay in the system keychain, or encrypted in FormFabric's data folder where there is none.
2. Turn the Model Assistant on there (it is off by default).
3. Window, Model Assistant opens its tab in the dock. Ask in plain words; it changes the garment through FormFabric's own commands, each one undoable.

## Agents

| Where | What |
| --- | --- |
| Window, Show Terminal | a shell in the dock (not on Android) |
| Window, Claude Code | a Claude Code tab in the dock (not on Android) |
| The dock's tabs | Claude Code, Codex, OpenCode, Grok Build, Cursor, Antigravity and Ollama, each connected to FormFabric; Install OpenCode and Install Ollama when missing |
| Outside agents | started anywhere and connected with `./formfabric agents install` (Claude Code, Codex, Cursor, Antigravity) |

A tool that changes the garment asks you first in the window; reading never asks. When no window is open, or you decline, the change is refused. Preferences, Plugins, Connected Apps, **Allow outside agents** turns outside agents on or off, and shows the agent address.

## Related

[[User-Manual]] · [[Manual-Settings-and-Shortcuts]] · [[Agents-and-MCP]]
