# Trims

Trims are the details added to a garment: buttons, zippers, stitching, edge finishes, prints and quilting. Most are hardware or render data attached to a panel; some (piping, binding, elastic, quilting) generate real panels and real seams.

## Where it lives

| Path | Holds |
| --- | --- |
| `native/crates/ffb-commands/src/trim_cmds/` | trim commands and the hardware model |
| `frontend/src/workspace/trims/` | the Trims panel, tools, 3D hook, images |

## Commands

| Trim | Commands | What happens |
| --- | --- | --- |
| Styles | `style_create`, `style_update`, `style_delete`, `style_list` | named styles for buttons, buttonholes, zippers, topstitch, puckering and imported trims; a style in use cannot be deleted |
| Buttons | `button_add`, `buttonhole_add`, `button_fasten`, `hardware_move`, `hardware_delete` | a button is a small rigid disc on the panel triangle; fastening holds a button to a buttonhole with a pair constraint during the simulation (Shift+B, Shift+H, Shift+F, Shift+A) |
| Accessories | `accessory_kinds`, `accessory_create`, `accessory_edit`, `accessory_add`, `accessory_row`, `accessory_fasten`, `accessory_mesh`, `accessory_delete` | 36 ready-made buttons, snaps, studs, rings, buckles, hooks, clasps, cord parts and ornaments, and custom ones built from shapes; see below |
| Zippers | `zipper_add`, `zipper_set`, `zipper_delete` | two sides listed in the zipping direction; the closed part binds like a seam, the open part does not; `zipper_set` sets how far it is closed (Shift+Z). The 3D View and the exports show tape, teeth, stops and a slider with its pull |
| Stitching | `stitch_add`, `stitch_set`, `stitch_delete`, `fray_add` | topstitch or puckering along spans at an offset; render data with slight stiffening; fray is a stitch whose style carries the fray length (Shift+S) |
| Edge finishes | `finish_add`, `finish_set`, `finish_delete` | piping and binding make a strip panel sewn by a real seam; elastic and shirring act through a seam ratio; hem marks a turned hem of `width` depth and 1 to 4 `layers`, whose band carries (1 + layers) times the mass and thickness and (1 + layers) squared times the bending (Shift+E) |
| Prints | `print_add`, `print_set`, `print_delete` | an image on a panel face with position, rotation, size and optional emboss (Shift+I) |
| Quilting | `quilt_make` | clones a panel as a lining with opposite pressure and sews fold lines |
| Imported trims | `trim_import` | an OBJ or FBX becomes a rigid trim glued to a panel point, recentred and scaled to millimetres, stored inside the project; an FBX takes its units from the file header, `scale` is an extra multiplier and `up` is ignored; limits 8 MB and 20,000 triangles |
| Inspection | `trim_debug` | read only: what the simulation would read from the trims right now |

## Accessories

An accessory is a style of the garment whose `parts` describe a solid. The engine builds the solid (`native/crates/ffb-pattern/src/trim/solid.rs` for the shapes, `accessory.rs` for the kinds and the parts, `zipparts.rs` for zips), so the 3D View, every export format and an agent see the same thing. Its size and its weight are read from the solid and go into the simulation, where it is a rigid piece held at a point of the cloth.

- `accessory_kinds` lists the kinds, the finishes (brass, silver, gunmetal, resin, horn, wood, leather and the rest) and the shapes. With `kind` it also gives the parts that kind is built from, which is the easiest start for a custom one.
- A part is `{shape, at, turn, finish, color}` and the sizes of its shape in millimetres, with x and y along the cloth and z out of it: `disc`, `ball`, `lathe` (a profile turned round z), `plate` (an outline with holes), `cuboid`, `ring`, `loop` and `wire` (a bent wire). An accessory has at most 64 parts.
- `accessory_add` makes and places one in a single step. `accessory_row` places a row in even steps, and with `partner` the matching buttonholes or other halves on another panel, fastened in pairs.
- `accessory_fasten` holds two halves together in the simulation: snap halves, a hook and its eye, the halves of a buckle.
- A zipper style takes `preset` (metal, plastic, nylon or invisible teeth), `width`, `finish`, `color`, `tape_color` and `pull` (tab, ring, bar, drop, cord or none), or `pull_parts` for a pull of your own.
- In the window: Sew, Trims Panel, Accessories. Pick one or build one from shapes, turn it about in the preview, then place it on a panel, add it to the garment or save it to the library for other garments.

## Notes

- A strip made by `finish_add` starts on the edge it is sewn to, as the garment is worn at that moment.
- Deleting a finish removes its generated strip panels and every seam touching them in one undo step.
- `finish_add` kind `skive` (with `percent` 0 to 100, default 50) is the inverse of bond: it scales the bending stiffness of a band along the chosen edge by one minus the percent (floor 5 percent) and the solver thickness by the same factor (floor 10 percent); stretch and shear are untouched. `finish_set` refuses `strength` on a skive and `percent` on other kinds.
- Trim styles can be kept in the Library as kind `trim`, see [[Library-Snapshots-and-Components]].

## Contract for new trims

A trim that affects the simulation must say how, in its command description (rigid disc, pair constraint, binding, stiffening). Render-only data must not change the solver. Generated panels must be recorded so deleting the trim removes them.
