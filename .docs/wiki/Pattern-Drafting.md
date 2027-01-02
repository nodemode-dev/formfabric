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
- `pattern_inner_line` and `pattern_inner_shape` add darts, fold lines and guides. `pattern_set_inner` changes an inner line's role (fold angle, strength); [[Sewing]] says how the angles are measured.
- Shape curves with `pattern_curvature` or `pattern_set_handle`; add detail with `pattern_add_point` or `pattern_split_line`; remove with `pattern_delete_point`; change a point's kind with `pattern_set_point_kind`; relax noise with `pattern_smooth`.
- `pattern_move_point` moves one point (window key Z). `pattern_begin_drag` and `pattern_end_drag` group a mouse drag into one undo step.
- `pattern_transform` moves, rotates, scales or mirrors panels (key A); `pattern_duplicate` (Mod+D), `pattern_delete` (Delete), `pattern_rename` (F2).
- `pattern_set_props` sets particle distance (the mesh edge length), mesh style, layer, inflation pressure and grain angle; the Inspector has a field for each. `pattern_grain_line` places the grain line. Mesh style delaunay is the refined constrained Delaunay mesh; lattice keeps the regular triangular lattice at the particle distance and refines only slivers where it meets the outline (12 degree floor); auto picks lattice for panels with creases that carry torsion.
- `pattern_cut` cuts a panel in two along a straight line; the new piece moves 20 mm away on the paper. Seams stay on their lines: where the cut crosses one, its side runs over both pieces. In 3D both pieces stay where the panel was, draped if it was draped. The cut edges are not sewn. Tacks, pins, pleat stitches and notches on the cut panel are removed.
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

A hand-drafted pattern follows the body through grade rules. `grade_rule_add` binds outline points of a panel to a body measurement (the names of `body_measure`, and on a body made from the pack its tapes: waist, hip, chest, thigh, neck and the rest), an axis (x or y on the paper) and a fraction, and stores the measurement's value now as the rule's base. `grade_apply` moves every rule's points by fraction times the change since its base, keeping the curve handles as they are, and takes the new value as the base; a grade that would make an outline cross itself is refused and nothing moves. `grade_fit` fits the girths from the paper, with no simulation: for each measurement given with its ease, the garment girth is the width of the panels its x rules sit on at the height of their points (each linked copy of a panel counts too, and a rule on a copy moves nothing of its own, because the copy is drawn from its source), the points move out or in until that girth equals the body's plus the ease, and the rules' fractions are set so the girth then follows the body one to one. `grade_report` lists the rules, what each would move now, and per measurement the garment girth against the body's. `grade_auto` (off by default) regrades after every change to the grading body (a slider, a pinned tape, a resize) inside the same undo step. In the Inspector, Grading adds a rule from the selected outline points (measurement and fraction), lists and removes the rules of the selected panel, and has Grade to body and Regrade automatically. Checked on the sample skirt: four hip rules, `grade_fit` with 40 mm of ease brought the paper girth from 1021.6 to 1011.2 mm on a 971.2 mm hip, and after the hips slider at 60 the regrade kept it at the new hip plus 40 mm.

A rule keeps to its points when the outline is edited: adding, splitting, deleting and rounding points, darts, slash and spread, mirroring and uneven scaling renumber it (a point added between two points of the same rule joins it, so the edge between them still moves as one). When an edit leaves a rule nothing to hold on to, the rule stays in the list marked "no longer fits", moves nothing, and is named in a notice and in the command's reply under `grade_rules`. That happens after a cut, after an unfold for the rules across the fold (rules along the fold take in both halves), when every point of the rule is deleted, when the panel is mirrored or unevenly scaled while turned to an odd angle, and when a generator or a tight panel draws the outline again with another number of points. `grade_fit` refuses a measurement that has such a rule, because its girth can no longer be read. Remove the rule and add it again on the points you want. Deleting a panel removes its rules, which are named the same way. Undo brings either back.

## Any garment in another size

`garment_size` makes the open garment in another letter size (`size`, XXS to 5XL) or to a person's girths (`measures`, with bust, waist and hip in millimetres), whoever drafted it. No grade rules are needed: where each piece sits on the body says what it is.

| Piece | How it is graded |
| --- | --- |
| On the trunk | outward from the centre line, 2.5 mm at the neck, 6 mm at the shoulder and a quarter of the change in girth at the side; upward above the armhole, downward below it |
| On an arm or a leg | round its middle and along it, less at the wrist and the ankle; a sleeve cap is then fitted so that it keeps its ease in the new armhole |
| A band, collar, cuff or waistband | along its length, part by part, by how much each seam it is sewn to grew; its height stays |
| A pocket or patch sewn on top | keeps its size, and the line it is sewn to moves with the piece under it |

The amounts are for one step of 60 mm of chest, as the samples are graded: an engineering choice, not a published standard. Seam ends, zips, stitches, buttons and prints move with the cloth they are on. The reply lists what each piece was taken for, its size before and after, and `largest_seam_drift`, how far any seam moved from the match it had. `guessed` names pieces that are sewn to nothing and were only scaled; check those. The garment starts from `from`, else from the size it was made in, else the body it is on counts as its size, so put the pieces round a body first.

`garment_size_run` makes several sizes at once and writes one project file for each, draped when `drape_frames` is given: `path` jacket.ffbrc gives jacket S.ffbrc, jacket M.ffbrc and so on. It replaces no file that is there already, and the open garment stays as it is. `garment_sizes` shows the charts. In the window: Pattern, Make Another Size, and Pattern, Make a Size Run.

Checked against the sample jacket and T-shirt drafted afresh in size L on MPFB2 Female and Male: the body pieces came out within 5 mm of the same width and 2 mm of the same length, the sleeves within 12 mm and the cuffs and bands within 16 mm. Across six samples the largest seam drift was 2.7 mm up to XL and 5.9 mm at 5XL.

## Tight panels

Stockings, leggings, sleeves and a bodysuit's torso are cut from the skin rather than drafted. `tight_cut` takes a region (`leg_left`, `leg_right`, `arm_left`, `arm_right`, `torso`) of a body standing with knees and elbows bent no more than 60 degrees, slices it every 20 mm across its own axis (the hip-knee-ankle or shoulder-elbow-wrist path, its direction turning through the joint over 100 mm; vertical for the torso), takes each slice's convex ring (what a tape follows), and resamples it to 48 points starting at the seam side (the back for legs and torso, the underside for sleeves). Each ring is offset by the clearance (default the fabric's thickness, else 0.3 mm); where another body surface comes within twice that plus 2 mm (inner thighs, an arm by the torso) the point counts as in contact and its offset is held to half the gap. The panel's width at each ring is the bounded shell girth times 1 + ease (default -0.20, torso -0.10); on a ring with contact points, their share of the ring's ease is carried to the next ring down. The rings are unrolled into one panel whose top and bottom are whole rings and whose long edges are sewn to each other as one seam, and the panel is placed on the shell, standing off the skin by the solver's collision offset too, ready to simulate. The top of a leg sits `drop` (20 mm) below the crotch, of a sleeve below where the arm parts from the torso, of the torso below the armpits; `length` shortens it. The open ends are contact bands (`band`, 25 mm each): the solver gives them a tensile compliance that grows linearly with strain (`softening`, default 2), up to 1.5 times, then linear again, so a band holds without biting and cannot run away. `tight_list` reports each tight panel's settings and rings (skin, shell and bounded girth, ease, width, contact points); `tight_set` cuts a panel again from the body as it is now with changed settings, keeping its id, name, fabric and paper place; `tight_clear` forgets the record (the panel stays, its bands stop softening). In the window: Body drawer, Tight panels (region, ease, Cut tight panel).

Measured on MPFB2 Female (dev build): a left stocking cut in 0.05 s, 34 rings over 644 mm, thigh 548 mm, knee 343, ankle 181; a sleeve 381 mm, upper arm 289, wrist 125; the torso 409 mm from under the arms. In spandex stretch jersey on the `final` preset the stocking settled in 2 s of simulated time (62 s on this machine) about 4 mm off the skin at a mean strain of about 43 percent, with its foot end riding up from the ankle onto the calf. With the `fast` or `normal` preset the undersized tube pushed through the leg after about one second and slid off, so `tight_cut` says to use `final` (or `quality`). A stiff woven fabric cannot take the default ease and gives local strains of several hundred percent; use a knit. On MPFB2 Female the thighs do not touch below the crotch, so the leg rings had no contact points; contact appeared on the first ring of a sleeve and of the torso with a 5 mm clearance.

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
