# Animate and Output

Once a garment drapes well, the Animate workspace moves the body and records the cloth over time, and the Output menu turns the result into files other tools read: UVs, retopology, baked maps, game-ready meshes and technical drawings. Render sends the garment to FormShot. The developer detail is on [[Animation]], [[Export-and-UV]] and [[Rendering-in-FormShot]].

## Animate

Open the Animate tab (or Window, Animate); View, Timeline shows the timeline.

| What | How |
| --- | --- |
| Bring in motion | Import motion: a BVH, glTF or GLB animation, or an FBX take; Motion takes lists the takes in a file |
| Place it on the timeline | Edit motion: its start frame and lead-in; Remove motion |
| Keys | Set key and Remove key on a body's pose or measurements, wind, panel state, fabric values or pins; Auto key keys every change to a keyed property |
| Morph | Set body morph turns one body into another over frames |
| Preview | Preview frame poses the bodies at a frame without simulating the cloth |
| Record | Record animation steps the cloth through every frame into a cache layer; Stop recording keeps what was recorded; Store recording saves it |
| Play | Play cache, Pause playback, Show cache frame |
| Cache layers | Edit cache layer, Cut, Merge, Move, Lock, Remove |

These commands are in no menu of their own: use the timeline, or Edit, Search commands... (Ctrl+K).

### Steps: record a walk

1. Drape the garment first.
2. On the timeline, Import Motion and pick the clip; Simulate Cloth records it in one go (30 frames to settle, a 20 frame lead-in, then the clip).
3. Play it back from the cache. Export it from File, Export as Alembic, MDD or PC2 for other 3D apps.

Known: a walk can show cloth crossing itself, and FBX motion has not been tried in the app ([[Animation]]).

## Output

| Menu row | What it does |
| --- | --- |
| Output Panel | the export and output panel |
| UV Editor | UV islands, packing, per-island settings (also Window, UV) |
| Retopo Guides | guides for a quad remesh (also Window, Retopo) |
| Topology Tool | draw quad topology by hand: points, shapes, lines, merges, then remesh from it |
| Bake Maps... | normal, ambient occlusion and other maps |
| Game-Ready... | a game-ready mesh with its maps |

File, Export lists each format (OBJ, glTF, GLB, FBX, USD, Alembic, MDD, PC2), then Export Formats and Export. Export Schematic writes a technical drawing; Write Capture writes captures ([[Visualization-and-Capture]]).

## Render and Live Link

| Command | What it does |
| --- | --- |
| Send to FormShot | sends the garment and figures to a FormShot running on this computer, which lights and renders them |
| Stop Following in FormShot, FormShot Link | stop sending changes; the link's state |
| Start Live Link, Stop Live Link, Live Link State | streaming to Unreal; written and checked as files only, never run against Unreal |

The Render tab sets up the window for this.

## On Android

Exports and File, Save a Copy to the Device go out through Android's save sheet ([[Manual-Android-and-Touch]]). The GPU solver stays on the desktop.

## Related

[[User-Manual]] · [[Manual-Drape-Body-and-Fabric]] · [[Manual-Home-and-Files]]
