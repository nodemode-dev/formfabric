# Sewing

A seam joins a side of one panel to a side of another. Each side is a list of spans of outline or inner-line segments. During the drape the solver binds the two sides together, so the flat pieces close into a garment.

## Where it lives

| Path | Holds |
| --- | --- |
| `native/crates/ffb-commands/src/sew_cmds/` | seams, tacks, pleats, gathers, automatic sewing |
| `native/crates/ffb-sim/src/` | seam binding and the closing phase in the solver |
| `frontend/src/workspace/drape/seams.ts` | the Sew tab and seam picking |

## Making seams

| Command | Does |
| --- | --- |
| `sew_segment` | sews one whole segment to another; `reversed` defaults to true, which suits counter-clockwise outlines meeting along a shared edge; a `ratio` above 1 gathers |
| `sew_free` | sews a span of one segment (curve parameters `t0` to `t1`) to a span of another, so a seam can start and end anywhere |
| `sew_multi` | sews a list of spans to another list as one seam, for a sleeve cap into an armhole made of front and back pieces |
| `sew_auto` | proposes seams from the notches; `apply` true creates them as one undo step; pairs need equal notch counts and are chosen together as one minimum-cost assignment |
| `sew_pleat` | knife or box pleats on a panel with fold lines and closing seams; creases carry a `torsion` (default 1) and `stitch` adds pleat stitches at the top of each pleat |
| `sew_gather` | gathers side b onto side a at a ratio of 1 or more; `profile` (soft or pleat) and `open` (0 to 1) start the drape with the gathered edge already opened into folds |
| `sew_edit`, `sew_flip`, `sew_delete`, `sew_list` | change fields (sides, reversed, fold, ratio, tension), reverse side b, remove, list with side lengths and pleat stitches |
| `sew_weld` | joins the sewn samples of both sides into shared solver particles (off by default) |
| `sew_stitch_rule` | gives a seam a stitch spacing, so both sides mesh with the same sample count |
| `pleat_stitch_add`, `pleat_stitch_delete` | short soft links between two points of one panel that hold a pleat laid without a seam |
| `tack_add`, `tack_delete` | temporary point-to-point constraints between panel points or to a body point |
| `sew_rip`, `sew_mend` | leave seams out of the simulation without deleting them, and close them again |

## Welds, stitch counts, pleats and gathers

- The stitch rule: both sides get max(round(length a / spacing), round(length b / spacing)) samples, at least one per segment, shared out over the side's segments by length and placed at equal material distance along each curve. It needs both sides on whole outline segments; `pattern_validate` reports a rule that cannot apply. It overrides the natural count, and also applies to gathered seams, which is what makes a gather even. The samples of the two sides are sewn in order, first to first and last to last, also where the corners of one side do not face those of the other.
- A welded seam is assembled with one solver particle per pair of sewn samples, joined transitively across seams that meet (a corner where three seams meet becomes one particle). Each panel keeps its own UVs and its own vertex numbering everywhere outside the solver: streamed positions, `sim_positions`, pins, grabbing, caches and export all read per-panel vertices, expanded from the shared particles. Only lined-up samples weld (bindings within 20 percent of a vertex), so give a welded seam a stitch rule. `sim_state` reports `welded` (vertices, particles, merged). Recorded caches keep the weld set they were recorded with; `anim_get` marks a cache `weld_changed` once the weld set differs.
- Fold angles are measured on the front of the cloth: 180 is flat, 90 folds to the front, 270 to the back. A fold set to 0 or 360 rests 15 degrees short of closed, so that it keeps its side. A seam with a custom fold bends to its angle in 3D when it is welded and its fold strength is above 0; a seam that is not welded stays free to turn.
- Projects, snapshots and components saved before v0.68.0 carry folds that the solver of that time bent differently: the angle reached it unturned, and seams did not bend. Opening one marks each fold where that makes a difference with `earlier_fold`, and a marked fold keeps bending the old way (the mark is saved with it, and its copies have it too). `file_open` and `sim_state` count them in `earlier_folds`. A new fold angle or role takes the mark off that fold, `fold_as_drawn` off all of them as one undo step. The limit that made sleeves climb the body is not kept for anything: it was a fault of the solver, not part of the garment.
- Pleat physics: a crease's torsion multiplies its hinge stiffness by 1 + torsion times its length over 300 mm (clamped to a quarter and four times). Pleat stitches are links pulled to 0.5 mm with a stiffness of up to the cloth's stretch stiffness. A panel whose mesh style is auto meshes as a regular lattice once it carries a crease with torsion.
- Gather profiles: the folds are sized to the excess (wavelength from 2.5 particle distances, at least 12 mm, so the mesh can resolve them), walked at constant material distance along side b, and fade into the panel over one wavelength. Soft folds lift to both faces; pleat folds lift to one face and slide back under their ridge. Rest lengths are untouched.

## Checking before a drape

`sew_check` lists seams whose side lengths differ by more than a tolerance (default 1 mm), measured as side b minus ratio times side a. `sew_bindings` counts the solver bindings the seams produce on the current meshes. A full 1:1 seam forces both segments to the same number of mesh vertices, which is why the mesh follows the seams (`mesh_build`).

## Auto sewing and its limit

`sew_auto` only considers open outline segments that carry notches. Segments given the same join tag in one call pair at zero cost, and when both panels are placed in 3D a small distance term settles ties. The layer rank between sublayers of one seam is not built, by design (a patent constraint recorded in the planning notes); seams carry a `side` field instead.

## Sewing in the window

Switch to the Sew tab, click a segment, click its partner, and press B to edit the seam in the Inspector. The Sew menu lists every `sew_` command and the Drape menu the simulation commands. A seam that is wrong in length shows in `sew_check` before you drape; fix it with `pattern_match_length` or a ratio.

## Contract for new sewing work

- Seams are ordinary records in the garment; anything that joins panels later (finishes, Components, quilting) must create real seams through the same model, not a parallel structure.
- A new seam command must keep span ends valid when points are edited, and must release forced vertex counts on delete.
