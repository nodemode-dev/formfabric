# Home and Files

Home is where FormFabric opens while no garment is open: start a new garment, open one, or pick a template. Garments are saved as `.ffbrc` projects; exports write the formats other tools read.

## Home

| Part | What it does |
| --- | --- |
| Start from your pattern or a template | **Blank garment**, **Open file** (Choose a file), and the templates (Search templates) with **Use template** |
| Recent garments | your recent garments with previews; See all; each has Open, Duplicate, Pin to list, Remove from recent, Move to Trash |
| Pinned | garments you pinned to the list |
| Trash | garments moved to the Trash: restore them, Delete permanently, or Empty Trash |
| Demos | demos of the app |
| Agents, Use your agent | how to connect an agent ([[Manual-Library-and-Assistants]]) |
| Preferences | Preferences |
| Back to Workspace | leaves Home while a garment is open (also Escape) |

File, Home (Ctrl+Alt+H, Cmd+Option+H on a Mac), or the brand mark brings Home back. Preferences, General: "Show Home screen at launch" and "Show Home screen when the last document closes" (both on by default).

Garments are saved by default into the Garments folder of FormFabric's data folder; from Home a garment there can be opened, duplicated, moved to Trash, restored or deleted for good. A file outside that folder is never moved or deleted: Home only offers to remove it from the recent list.

## Opening and saving

| Menu row | Key | What it does |
| --- | --- | --- |
| File, New Project | Ctrl+N | an empty garment in millimetres |
| File, Open Project | Ctrl+O | a `.ffbrc` project |
| File, Open Recent | | the last ten, and Clear Recent |
| File, Open Sample | | T-shirt, Zip jacket, A-line skirt or Sleeveless dress, drafted on Current body, MPFB2 Female or MPFB2 Male, sewn and placed |
| File, Save Project | Ctrl+S | writes the `.ffbrc` project |
| File, Save As... | Ctrl+Shift+S | to another file |
| File, Save a Copy to the Device... | | Android only: a copy through the save sheet |
| File, Close Garment | Ctrl+W (desktop), Ctrl+Alt+W (browser) | closes it |
| File, Exit | Ctrl+Q (desktop) | quits |

If the open garment has unsaved edits, Open Sample asks first. After a crash FormFabric offers to recover the garment on the next start ([[Recovery]]).

## Files

| Kind | Extension |
| --- | --- |
| Project | `.ffbrc` (a zip with the garment and its snapshots) |
| Fabric | `.ffab` |
| Trims and styles | `.ffstyle` |
| Component | `.ffcomp` |
| Pose, motion, placement | `.ffpose`, `.ffmotion`, `.ffplace` |
| Pattern exchange | DXF, AAMA included (Import DXF, Export DXF) |

All lengths are kept in millimetres; View, Millimetres, Centimetres or Inches changes only how they show.

## Exporting

File, Export lists each format, then Export Formats (what can be written) and Export:

| Format | For |
| --- | --- |
| OBJ, glTF, GLB, FBX, USD | the draped garment with UVs and materials, for 3D apps and engines |
| Alembic, MDD, PC2 | a recorded animation's cloth over time |

The Output menu adds baked maps, game-ready meshes and technical drawings ([[Manual-Animate-and-Output]]). Export details are on [[Export-and-UV]]; Alembic files come from FormFabric's own writer and have not yet been checked by the owner in Blender.

## Saving on Android

On Android every save goes through Android's save sheet (ACTION_CREATE_DOCUMENT), so you choose the folder and the name: File, Save a Copy to the Device... and every export. `.ffbrc` projects and DXF patterns open from Files or Share. See [[Manual-Android-and-Touch]].

## Related

[[User-Manual]] · [[Manual-Library-and-Assistants]] · [[Getting-Started]]
