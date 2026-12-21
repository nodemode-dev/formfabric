# Pattern drafting

A garment is a list of panels. Each panel is an outline of points with optional Bezier handles, plus inner lines and inner shapes, notches and a grain line. The Pattern View draws and edits them; every edit is one undoable engine command.

## Where it lives

| Path | Holds |
| --- | --- |
| `native/crates/ffb-pattern/src/` | the document model: panels, points, seams, components |
| `native/crates/ffb-commands/src/pattern_cmds/` | draw, edit and measure commands |
| `native/crates/ffb-commands/src/pattern_tools_cmds/` | seam allowance, offsets, notches, darts, slash and spread, mirror links |
| `native/crates/ffb-commands/src/exchange_cmds/` | DXF-AAMA import and export |
| `frontend/src/workspace/pattern-view/` | the 2D canvas, tools, rulers, snapping, measure |
| `frontend/src/workspace/inspector/` | the Inspector sections for the selected panel |

## Drawing

- `pattern_rectangle` (x, y, width, height), `pattern_ellipse`, and `pattern_draw_panel` with `points` in order around the outline. A point has a kind (corner, curve or smooth) and optional `h_in` and `h_out` handles as offsets. A segment is a cubic Bezier when either end has a handle, otherwise a straight line.
- `pattern_inner_line` and `pattern_inner_shape` add darts, fold lines and guides. `pattern_set_inner` changes an inner line's role (fold angle, strength).
- Shape curves with `pattern_curvature` or `pattern_set_handle`; add detail with `pattern_add_point` or `pattern_split_line`; remove with `pattern_delete_point`; change a point's kind with `pattern_set_point_kind`; relax noise with `pattern_smooth`.
- `pattern_move_point` moves one point (window key Z). `pattern_begin_drag` and `pattern_end_drag` group a mouse drag into one undo step.
- `pattern_transform` moves, rotates, scales or mirrors panels (key A); `pattern_duplicate` (Mod+D), `pattern_delete` (Delete), `pattern_rename` (F2).
- `pattern_set_props` sets particle distance (the mesh edge length), mesh style, layer, inflation pressure and grain angle; the Inspector has a field for each. `pattern_grain_line` places the grain line. Mesh style delaunay is the refined constrained Delaunay mesh; lattice keeps the regular triangular lattice at the particle distance and refines only slivers where it meets the outline (12 degree floor); auto picks lattice for panels with creases that carry torsion.
- `pattern_cut` cuts a panel in two along a straight line; the new piece moves 20 mm away on the paper. Seams, tacks, pins and pleat stitches on the cut panel are removed, as their segments no longer exist.
- `pattern_validate` checks the whole garment without changing it (outlines, coordinates within 50,000 mm, names, particle distances, seam ends, stitch rules, welds, gather profiles, tacks, pleat stitches, hems) and lists each issue as an error or a warning.

## Skirt generators

`generate_skirt` drafts a skirt from numbers as ordinary panels and seams; `kind` is straight, a_line, circle, half_circle, quarter_circle, gored, knife, box or dirndl. Waist, hip, waist-to-hip depth and length (waist to knee) are measured on the body unless given; ease (default 40 mm) goes on the hip, at most 15 mm of it on the waist.

| Kind | Drafted as |
| --- | --- |
| straight, a_line | front and back, waist to hip straight, then straight down (a_line opens by `flare`, default 8 degrees) |
| gored | `gores` panels (default 6) shaped the same way, flare default 10 degrees |
| circle, half_circle, quarter_circle | annular sectors whose waist radius is the waist over the swept angle, split into `gores` sections (default 2) |
| knife, box | front and back rectangles with the pleat cloth added, crease lines with torsion (outer fold to the back, inner crease to the front), pleat stitches at the waist and the hip, a waistband sewn with a pleat gather; particle distance two fifths of the pleat depth, so a pleat has five lattice columns |
| dirndl | front and back rectangles `ratio` times the waist (default 2), gathered onto a waistband with a soft gather |

With `place` (default true) the panels are wrapped round the body at the waist: each depth below the waist goes onto a circle of the skirt's own girth at that depth (never inside the body plus 12 mm), lowered so the drafted length is kept; a full circle therefore starts as a flat disc and falls when draped, and pleats start laid by `open`. The record is stored in the garment (`generators`): `generate_list` shows it with the values in use, `generate_update` changes values and redrafts in place, `generate_detach` turns the panels into ordinary ones. While `follow_body` holds, `body_resize`, `body_load_default` and `body_import` redraft it from the new measurements in the same undo step. The Inspector shows the generator of the selected panel with its length, ease, flare, count, depth, ratio and opening; an empty field goes back to the measured or default value. A garment estimated over 64,000 particles gets a warning. The body's sliders and pinned tapes (`shape_set`, `shape_reset`, `shape_pin`, `shape_unpin`) redraft it the same way.

## Grading to the body

A hand-drafted pattern follows the body through grade rules. `grade_rule_add` binds outline points of a panel to a body measurement (the names of `body_measure`, and on a body made from the pack its tapes: waist, hip, chest, thigh, neck and the rest), an axis (x or y on the paper) and a fraction, and stores the measurement's value now as the rule's base. `grade_apply` moves every rule's points by fraction times the change since its base, keeping the curve handles as they are, and takes the new value as the base; a grade that would make an outline cross itself is refused and nothing moves. `grade_fit` fits the girths from the paper, with no simulation: for each measurement given with its ease, the garment girth is the width of the panels its x rules sit on at the height of their points (a linked panel counts twice), the points move out or in until that girth equals the body's plus the ease, and the rules' fractions are set so the girth then follows the body one to one. `grade_report` lists the rules, what each would move now, and per measurement the garment girth against the body's. `grade_auto` (off by default) regrades after every change to the grading body (a slider, a pinned tape, a resize) inside the same undo step. In the Inspector, Grading adds a rule from the selected outline points (measurement and fraction), lists and removes the rules of the selected panel, and has Grade to body and Regrade automatically. Checked on the sample skirt: four hip rules, `grade_fit` with 40 mm of ease brought the paper girth from 1021.6 to 1011.2 mm on a 971.2 mm hip, and after the hips slider at 60 the regrade kept it at the new hip plus 40 mm.

## Allowance, notches and pattern tools

| Command | Does |
| --- | --- |
| `pattern_seam_allowance` | adds an allowance offset to chosen segments |
| `pattern_offset_outline` | offsets an outline inward or outward |
| `pattern_notch_add`, `pattern_notch_set`, `pattern_notch_delete` | notches on outline segments; they drive automatic sewing |
| `pattern_segment_lengths`, `pattern_match_length` | read segment lengths; adjust one segment to match another |
| `pattern_dart`, `pattern_slash_spread`, `pattern_unfold`, `pattern_spiral`, `pattern_trace` | dart, slash and spread, unfolding a symmetric half, spiral and tracing tools |
| `pattern_mirror_link`, `pattern_instance`, `pattern_unlink` | linked mirrored or instanced copies that follow their source |

## Measuring and snapping

`pattern_measure` returns segment lengths, perimeter and area in millimetres. `pattern_snap` is read only and reports where a point would snap and to what. The View menu toggles grid, point and edge snapping and the display unit (mm, cm, in); rulers and the measure tool are in the Pattern View. `panel_state` is a simulation property (freeze, disable, stiffen), not a drafting one.

## Exchange

`exchange_import_dxf` and `exchange_export_dxf` read and write DXF-AAMA (and plain DXF) following the public ASTM D6673 conventions. A round trip stayed within 0.046 mm on outlines and 0.027 mm on notches in the recorded checks. `schematic_export` writes a flat technical drawing, see [[Visualization-and-Capture]].

## Contract for new pattern work

- A new drafting command is declared only in `ffb-commands`; the menus, palette, MCP and skill reference pick it up after `./formfabric engine build` and `./formfabric agents sync`.
- Seam spans follow point edits, but not dart, slash, offset or inner-line edits (open item): check `sew_check` after such edits.
- Add the interface strings to every language table in `frontend/src/ui/i18n/`.
