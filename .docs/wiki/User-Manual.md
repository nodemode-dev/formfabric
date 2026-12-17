# User Manual

This is the FormFabric user manual: how to make a garment with the app, written for the person drafting and draping rather than for a developer. FormFabric drafts sewing patterns in 2D, sews the panels together, drapes them on a body with a cloth simulation, animates the result and exports it. It runs as a desktop app on macOS, Windows and Linux, in a browser from a checkout, and (in testing) on Android.

These pages are checked against the menu list (`frontend/src/shell/menus.ts`), the window's commands (`frontend/src/shell/window-commands.ts`), Preferences (`frontend/src/ui/settings.ts`) and the engine's command catalogue (`python/formfabric/catalogue.json`, 262 commands) at v0.48.2. The subsystem pages ([[Pattern-Drafting]], [[Sewing]], [[Draping-and-the-Solver]] and the rest) go deeper on each area.

## The window

| Part | What it is |
| --- | --- |
| Titlebar | on Linux and Windows: the menus, the workspace tabs and the window buttons. On macOS the menus are in the menu bar at the top of the screen |
| Workspace tabs | Pattern, Sew, Drape, Animate, Render: each sets up the window for one stage of the work (also Window, then the same names) |
| Pattern view | the 2D panels, drawn and edited with the Pattern tools |
| 3D view | the garment on the body, where it drapes |
| Inspector | the selected panel, seam, fabric or trim, with its fields |
| Panels and drawers | Library, Snapshots, Components, Object Browser and the Assistant (Window menu), Body Panel (Body menu), Trims Panel (Sew menu), Timeline (View menu), Output Panel (Output menu) |
| Agent dock | Show Terminal, Claude Code and the Model Assistant (Window menu) |
| Status bar | what is going on and the engine's state |

View, Pattern Only, Pattern and 3D, and 3D Only switch between the 2D and 3D views.

## The menus

| Menu | What is in it | Page |
| --- | --- | --- |
| File | Home (Ctrl+Alt+H), New Project (Ctrl+N), Open Project (Ctrl+O), Open Recent, Open Sample (T-shirt, A-line skirt, Sleeveless dress, each on Current body, MPFB2 Female or MPFB2 Male), Save Project (Ctrl+S), Save As... (Ctrl+Shift+S), Save a Copy to the Device... (Android), Export (each format, then Export Formats and Export), Close Garment, Exit | [[Manual-Home-and-Files]] |
| Edit | Undo (Ctrl+Z), Redo (Ctrl+Shift+Z), History, Cut, Copy, Paste, Select All, Duplicate (Ctrl+D), Delete Panels (Delete), Rename Panel (F2), Search commands... (Ctrl+K), Keyboard Shortcuts... (Ctrl+/), Preferences... (Ctrl+,), Preferences (each section) | [[Manual-Settings-and-Shortcuts]] |
| Pattern | Draw Panel, Rectangle, Ellipse, Inner Shape, Inner Line, Transform (A), Curvature, Split Line, Add Point, Delete Point, Point Kind, Smooth Corners, Measure, then every other pattern command | [[Manual-Pattern]] |
| Sew | every sewing command: seams, tacks, pleats, gathers, buttons, zippers, stitches, edge finishes, quilts, trims | [[Manual-Sew-and-Trims]] |
| Drape | every simulation command: build, place, simulate (Space), pins, pinch, wind, fit shell | [[Manual-Drape-Body-and-Fabric]] |
| Body | add, import, pose, measure and place on bodies | [[Manual-Drape-Body-and-Fabric]] |
| Fabric | presets, fabrics, colourways, the Fabric Lab, the Drape Test | [[Manual-Drape-Body-and-Fabric]] |
| Output | Output Panel, UV Editor, Retopo Guides, Topology Tool, Bake Maps..., Game-Ready... | [[Manual-Animate-and-Output]] |
| View | Pattern Only, Pattern and 3D, 3D Only, Snap to Grid, Snap to Points, Snap to Edges, Millimetres, Centimetres, Inches, Zoom In, Zoom Out, Actual Size, Light or Dark, Use the Desktop's Titlebar (Linux), then the view commands (fit map, measures, lights, views, compare states, scene tree) | [[Manual-Settings-and-Shortcuts]] |
| Window | Pattern, Sew, Drape, Animate, Render, UV, Retopo, Library, Snapshots, Components, Object Browser, Assistant, Show Terminal, Claude Code, Model Assistant, Layouts (saved layouts, Save Layout..., Delete Layout...), Key Hints, Export Settings..., Import Settings... | [[Manual-Library-and-Assistants]] |
| Help | Keyboard Shortcuts..., Demos, Source Code, Report an Issue..., Engine Info, Capabilities, About FormFabric | this page |

A menu row is there only when its command is; a menu with nothing in it shows "Nothing here yet". Commands that are in no menu (Import DXF, the animation commands, snapshots and the library list among them) are found with Edit, Search commands... (Ctrl+K). On a Mac read Cmd for Ctrl.

## Pages of this manual

- [[Manual-Home-and-Files]]: Home, the garment library, projects, samples, opening, saving and exporting
- [[Manual-Pattern]]: drawing and editing panels
- [[Manual-Sew-and-Trims]]: seams and everything sewn on
- [[Manual-Drape-Body-and-Fabric]]: bodies, fabrics and the simulation
- [[Manual-Animate-and-Output]]: motion, recording, UV, retopology, baking and rendering
- [[Manual-Library-and-Assistants]]: the library, snapshots, components, the Assistant, the Model Assistant and agents
- [[Manual-Settings-and-Shortcuts]]: every Preferences section and the shortcuts
- [[Manual-Android-and-Touch]]: FormFabric on Android

## Common tasks

**Drape a sample**
1. File, Open Sample, T-shirt, then a body.
2. Press Space to simulate. Press it again to stop; a sample settles in about 60 to 120 frames.
3. File, Save Project (Ctrl+S).

**Draw your own panel and sew it**
1. Pattern, Draw Panel (or Rectangle) and click the corners in the Pattern view.
2. Duplicate it (Ctrl+D) for the other side; Transform (A) to place it.
3. Switch to the Sew tab, click a segment, then its partner; press B to edit the seam in the Inspector.
4. Drape, Place Panel to put each panel around the body, then Space.

**Export for another 3D app**
File, Export, then the format (OBJ, glTF, GLB, FBX, USD, Alembic, MDD or PC2), and where to save it ([[Export-and-UV]]).

**Undo**
Ctrl+Z, Ctrl+Shift+Z to redo; Edit, History lists every step.

## When something goes wrong

- The window says the engine module is not built: from a checkout, `./formfabric engine build`.
- The drape does nothing: the panels are not placed. Drape, Place Panel, or open a sample.
- The garment crashed: on the next start FormFabric offers to recover it ([[Recovery]]).

More, for developers, on [[Troubleshooting]].
