# Settings and Shortcuts

Every Preferences section as the code has it at v0.48.2, including the settings that are shown but **not available yet** (greyed out, with a "Not available yet" note), and every shortcut.

## Opening Preferences

Edit, Preferences... (Ctrl+, , Cmd+, on a Mac), or Edit, Preferences and a section, or Preferences on Home. The section names sit in a rail on the left; the rail folds to icons.

## Sections

| Section | Settings | Notes |
| --- | --- | --- |
| General | Startup: Show Home screen at launch; Show Home screen when the last document closes. Recent Files: Recent files listed (0 to 40). Reset: Reset All Preferences... | "Look for updates at start" is shown but **not available yet** |
| Interface | Theme: the theme swatches (right-click one to favourite it), Accent, Accent intensity. Interface size: presets or Custom size (50 to 200%). Language and Text: Language, Interface text size. Motion and Notices: Enable animations, how long a notice stays | "Match system appearance", Light theme and Dark theme are **not available yet**. Theme and accent are shared with the other NodeMode apps on this device |
| Workspace | Layout: Layout at start (Pattern and 3D, Pattern only, 3D only), Remember the layout between sessions. Window: Use the desktop's titlebar (Linux), Add to the applications menu (AppImage). Settings File: Export Settings..., Import Settings... | the settings file holds preferences, shortcuts and saved layouts as one JSON file |
| Performance | Graphics: Use the graphics processor, Frame pacing. Threads: Worker threads | all **not available yet** |
| History & Cache | Undo: History steps kept, History kept in projects | **not available yet** |
| Pattern | Units; Grid and Snapping: Grid size (mm), Snap to the grid, Snap to points, Snap to edges; Sewing: Default seam allowance (mm) | lengths are always stored in millimetres |
| Drape | Simulation: Drape setting, Substeps per frame, Collision thickness (mm), Gravity | Grey numbers come with the drape setting; type your own, or clear the field to go back. Solver device is **not available yet**. Changes apply to the simulation as you make them |
| Viewport | Layout: 3D View toolbar (Top of the view, Bottom of the view). Renderer, Antialiasing; Scene: Shadows, Show the floor, Background | all but the toolbar are **not available yet** |
| Providers | Model Assistant: the provider, address, model, key and the switch ([[Manual-Library-and-Assistants]]) | |
| Plugins | Connected Apps: Allow outside agents, the agent address, the NodeMode address. Plugins | "No plugins are installed."; the NodeMode address is **not available yet** |

Interface languages: the window ships in many languages (one table per language in `frontend/src/ui/i18n/`); pick one in Interface, Language. German covers the names of all commands, fields and choices too; in the other languages some command names, and the fields of Exact Input, still show in English. The longer help for a field, messages from the engine and the answers of the assistant are English in every language.

## Themes and the titlebar

- View, Light or Dark switches between a light and a dark theme.
- On Linux and Windows FormFabric draws its own titlebar with the menus, minimise, maximise or restore and close, and resize edges on every side. On Linux, Preferences, Workspace, Use the desktop's titlebar (or View, Use the Desktop's Titlebar) gives the desktop's titlebar with the menus in a row under it.
- On macOS the menus are only in the menu bar at the top of the screen.

## Keyboard shortcuts

Edit, Keyboard Shortcuts... (Ctrl+/) lists every command and lets you change its keys; hold Ctrl (Cmd on a Mac) for a moment to see Key Hints for the current view (also Window, Key Hints). On a Mac read Cmd for Ctrl.

| Key | Does |
| --- | --- |
| Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S | New Project, Open Project, Save Project, Save As... |
| Ctrl+W (Ctrl+Alt+W in a browser) | Close Garment |
| Ctrl+Q | Exit (desktop) |
| Ctrl+Alt+H | Home |
| Ctrl+Z, Ctrl+Shift+Z | Undo, Redo |
| Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+A | Cut, Copy, Paste, Select All |
| Ctrl+K | Search commands... |
| Ctrl+/ | Keyboard Shortcuts... |
| Ctrl+, | Preferences... |
| Ctrl+=, Ctrl+-, Ctrl+0 | Zoom In, Zoom Out, Actual Size (interface size) |
| Ctrl+D | Duplicate panels |
| Delete | Delete Panels |
| F2 | Rename Panel |
| A | Transform |
| Z | Move Point |
| Shift+I | Add Print |
| B | Edit Seam |
| Shift+B, Shift+H, Shift+F, Shift+A | Add Button, Add Buttonhole, Fasten Button, Move Hardware |
| Shift+Z, Shift+S, Shift+E | Add Zipper, Add Stitch, Add Edge Finish |
| Space | Simulate (start or stop) |
| Shift+C | Pinch |
| Shift+X, Shift+L | Pin (Box), Pin (Lasso) |
| Shift+D | Fold place |
| Shift+K | Body tape |
| Escape | leave Home while a garment is open |

## Related

[[User-Manual]] · [[Manual-Library-and-Assistants]]
