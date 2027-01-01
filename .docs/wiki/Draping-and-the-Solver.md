# Draping and the solver

The drape runs the cloth simulation on the placed panels around the body. The Rust crate `ffb-sim` is the solver, `ffb-gpu` an optional wgpu compute path, and `native/crates/ffb-commands/src/sim_cmds/` the commands.

## Where it lives

| Path | Holds |
| --- | --- |
| `native/crates/ffb-sim/src/` | the model, vertex block descent (VBD), the implicit solver (`native/crates/ffb-sim/src/implicit/`), contact, self collision, energy |
| `native/crates/ffb-gpu/src/` | the GPU solver (`vbd.wgsl`, `contact.wgsl`) |
| `native/crates/ffb-neural/src/`, `native/crates/ffb-sim/src/neural.rs` | the neural method: the network, its checkpoint reader, and the step that drives it |
| `native/crates/ffb-mesh/src/` | constrained Delaunay meshing at the particle distance |
| `native/crates/ffb-commands/src/sim_cmds/` | `sim_` and `pin_` commands, wind, grab, pinch |
| `frontend/src/workspace/drape/` | the Drape bar, simulation panel, pins, panel states |

## Running a drape

1. `sim_reset` rebuilds the cloth from the garment and returns every panel to its placed state (frame zero).
2. `sim_step` with `frames` advances on the calling thread (60 to 120 frames settles a sample); `sim_start` and `sim_stop` run it in the background and stream positions to the window; `sim_toggle` is the Space key.
3. `sim_state` reports the frame, vertex count, seam gap, method, device and the last step statistics.
4. `sim_apply` writes the draped state into the document as one undo step (each panel gets the placement that best fits its draped vertices), so the shape survives saving; `sim_positions` reads vertices.
5. An edit of the pattern keeps the drape. When a panel's outline, mesh or size changes, `sim_cmds/carry.rs` reads the draped surface at the points of the new mesh, for the shape saved in the document as well as for a simulation that runs or is paused. New cloth past the old outline goes on flat from the nearest edge at its distance on paper, so it hangs on and is not stretched. A panel sewn to the edited one is carried over too when its mesh changes with it. Undo gives back the document as it was. A panel that is moved to another place on the body starts from there, and the browser preview, which has no solver, still lays a changed panel flat.
6. `sim_settle` steps until the cloth is still and stops there: every window (default 100 ms of simulated time, in whole frames) it takes the 95th percentile of how far each vertex moved, and after `after_ms` (default 500 ms) three quiet windows in a row (under `quiet_mm`, default 3 mm) end it. If `max_seconds` (default 2) runs out first, the quietest measured state is put back. During the settle only, `relaxation` (default 60 per second) adds velocity damping, exp(-relaxation h) per substep on top of the air damping; it is the `relaxation` field of the solver parameters and is 0 at all other times. The count is in frames, so a settle is repeatable. A position that goes non-finite or beyond 20 m stops it with the code `unstable`.

## Cloth packets

`sim_export_packet` writes the simulation's cloth as JSON (`formfabric-cloth-packet`, version 1, millimetres): positions (lists or base64 float32), triangles, the panel ranges, pins and targets, the body meshes, one fabric row per vertex, folds, links and weld pairs. The fabric row is formfabric's own interchange mapping of a fabric (`ffb_fabric::units::to_row` and `from_row`): areal mass in g/m2, bending and stretch as multiples of the default fabric (geometric means of the three bending values and of weft and warp stretch), and damping 0 to 1. `sim_import_packet` reads the positions of a packet or of another solver's result in the same vertex order and makes them the current state, velocities zero, ready for `sim_settle` or `sim_apply`.

## Presets

`sim_settings` with `preset` sets the quality; with no fields it reads the settings. Settings are not saved in the document. A session starts with `light`. In the window the last choice in the 3D View is kept for the next start.

| Preset | Block descent (substeps by iterations) | Implicit |
| --- | --- | --- |
| fast | 3 x 6 | 2 substeps, 2 Newton iterations |
| light | the same as normal | 3 substeps, up to 4 Newton iterations, tolerance 3e-3 |
| normal | 3 x 8, self contact on | 4 substeps, up to 6 Newton iterations, tolerance 1e-3, self contact on |
| quality | 8 x 15, self contact on | 5 substeps, up to 7 Newton iterations, self contact on |
| final | 12 x 25, self contact on | 6 substeps, up to 8 Newton iterations, self contact on |

Before v0.71.0 the implicit method stopped after 2 Newton iterations (3 with `final`), with the folds not solved yet, and the rest of the error kept the cloth trembling for as long as it ran. A substep now goes on until no point moves by more than 0.005 mm, or until the number in the table.

`light` is what a session ran before v0.68.0 while its state said `normal`. On the sample garments `normal` takes 2.3 to 3.5 times as long. Choose it where cloth lies on cloth: a knife pleated skirt ended 112 mm above where it was placed with `light` and 35 mm with `normal`. `sim_state` says so itself: `pleats` is true when a crease is closed (fold angle within 20 degrees of 0 or 360), and with a preset that lets cloth pass through itself `pleats_loose` is true and `note` names what to change.

Values given on top of a preset (`substeps`, `collision_thickness` and the others) make `preset` read `custom`; `base_preset` keeps the name it started from, and `preset_params` of `sim_settings` the values that preset has by itself. The window sends its preset and the person's own numbers in one call, so a change of preset does not drop them.

Other fields: `time_step` (1/240 to 1/15 s), `gravity`, `friction`, `collision_thickness`, `skin_offset`, `air_damping`, `self_collision`, and the closing phase (`close_frames`, `close_gap`, `seam_boost`) that starts a drape with stiffened seams, reduced gravity and strong damping so seams shut before the cloth falls. A garment whose seams have met takes its full weight from the fifth part of that phase on, so one that is put on closed is not held up for 50 frames. Once a seam has closed (within `close_gap`, or 5 mm) it stays closed: after every substep and frame its sides are brought back together and the joined point is kept outside the body, so seams do not pull open when the figure moves.

## Neural method

`sim_settings` with `method` `neural` runs the Neural Deformable Optimizer (NeDO, NVIDIA and Dalian University of Technology): a small graph network (113,574 parameters, crate `ffb-neural`) that reads the gradient of the same implicit Euler step the Implicit method solves, plus its own last gradient and step, and proposes the next step for every vertex. `iterations` is its budget per substep: more iterations, closer to the converged answer. Body contact is a penalty in the gradient and every step is projected out of the body. Self contact is Divide and Truncate (DAT, `native/crates/ffb-sim/src/dat.rs`): at each substep start every vertex-triangle and edge-edge pair within 20 mm is found, and after every step each pair gets a separating plane that no vertex may cross; a vertex also stays within 8.5 mm of where the pairs were found, and the pairs are found again when one reaches that edge. A thickness penalty (the collision thickness) in the gradient keeps layers apart, the truncation keeps them from crossing. Pairs that touch seam vertices are skipped so seams can close, as formfabric's own self contact does. The Neural method does not run the older self contact passes, whatever `self_collision` says, nor the seam hold (DAT keeps its seams shut). Like the other methods, it moves a body that is animated through the frame in smaller substeps instead of jumping it to the next pose: up to 8 sub-frames, as many as keep the fastest body point under 6 mm a sub-frame (before v0.69.1 the floor switched this off on the CPU, for every method). The Neural method then takes at least two substeps per sub-frame and looks for pairs within 9 mm, and a frame that tears the cloth (an edge at 1.8 times its length) is taken back and run again with two and then four times the substeps. On two CPU cores it is about 20 times slower than VBD and still lets a skirt ride up over a walk, so VBD stays the method for recording motion.

| Preset | Neural (substeps by iterations) |
| --- | --- |
| fast | 10 x 5 |
| light, normal | 10 x 10 |
| quality | 10 x 20, contact thickness 1.0 mm |
| final | 10 x 30, contact thickness 0.8 mm |

Measured on two shared CPU cores (sheets of 1,352 and 1,681 vertices, 40 to 60 frames): two sheets dropped on a floor cross nowhere with any method; a sheet dropped on a 150 mm sphere, folding onto itself, reached 169 crossed triangle pairs with Block Descent Quality and 146 with Implicit Quality, and none in any frame with Neural Fast and DAT.

Ten substeps at 30 frames per second is a step of 1/300 s, the step the model was trained at. The model is not included: choose Download model in the Solver section, or [[Models]]. Until it is there, the method runs Implicit and the state's `neural.error` says why. Measured on a hanging square on two shared CPU cores: 30 iterations match the converged stretch exactly and sit within 2 mm on average of the converged positions; the CPU path costs about 15 microseconds per vertex per iteration, so it is for checking and small pieces, and the GPU path (0.38.0) is where the speed comes from.

## Auto method

`method` is `auto` by default: implicit (Gauss-Newton with preconditioned conjugate gradients) on the CPU, and block descent (`vbd`) when the GPU runs, since the GPU solves VBD only. Naming `vbd` or `implicit` pins the choice. The implicit solver is the accuracy reference: a hanging square stays within 0.007 mm of the conjugate gradient reference.

Before v0.49.0 sewn garments used block descent, because the implicit solver at its normal preset (3 substeps, tolerance 3e-3) crumpled them. That was under-solving: at 4 substeps and 1e-3, the normal preset now, a sleeveless dress walks with 10 self-intersections, nothing through the body and seams near 0.1 mm (block descent: 55). Block descent in turn is unstable on light, firm fabric: started from the implicit solver's rest shape, a poplin drape specimen's fastest point grows two to three times a frame, edges stretch up to 39 percent and it never settles; smaller steps make it worse and only about 100 iterations hold it. On the drape test the implicit solver gives a drape coefficient that rises with the fabric's bending length across all 15 presets, as Cusick's measurements do.

## Contact and self contact

Contact reaches 40 mm per substep and stops a point that would go more than 10 mm into the body, with penetration at 0 mm on the sample garments in the recorded checks, also after a sudden change of pose. Self contact is on in Normal, Quality and Final, off in Fast and Light. Layer order comes from each panel's layer. `sim_compare` runs the interactive and reference solvers side by side and reports the vertex distance.

## Pins, grab, wind

`pin_add`, `pin_box` (Shift+X), `pin_lasso` (Shift+L), `pin_remove`, `pin_clear`; `sim_grab` holds a vertex as the mouse drag does; `sim_pinch` pulls a vertex with a falloff (Shift+C); `wind_set` sets directional or radial wind with strength, decay and turbulence; `panel_state` freezes, disables, stiffens or shrinks panels; `fold_place` folds a panel before the drape (Shift+D).

## GPU (opt-in)

`sim_settings` with `device` gpu needs an engine built with the `gpu` feature and an adapter; otherwise the state says unavailable and the simulation stays on the CPU. Recording motion uses it too. Since v0.47.0 a moving body is swept through each frame in sub-frames as on the CPU, and after each frame the CPU's seam hold and crossed-face push run on the read-back positions (`native/crates/ffb-gpu/src/solver.rs` `apply_fix`); on the MPFB2 walk the GPU path matches the CPU (seams under 0.6 mm, no poke-through). The GPU path runs block descent whole, and for the Neural method it runs the network (about four fifths of a neural step's work, `native/crates/ffb-gpu/src/neural.wgsl`) while the gradient and DAT stay on the CPU; `device_note` says which. It is not the default.

The network on the GPU was checked against upstream's PyTorch implementation on a software Vulkan device (llvmpipe): the largest difference is 3.3e-6 of the largest step, the same as the CPU path. Speed was not measured on a real GPU; a software device runs it far slower than the CPU and says nothing about real hardware. Moving the gradient and DAT to the GPU as well is the next step for this path.

## Rayon

The `ffb-sim` feature `rayon` is on by default for non-wasm builds; `RAYON_NUM_THREADS` limits threads. Block descent is deterministic for a given thread count and bit-identical across thread counts.

## Known limits

- VBD is unstable on light, firm fabric (see Auto method), which is why it runs only on the GPU by default; the GPU path has the same weakness. Use the drape test (`fabric_drape_test`) when changing either solver.
- Limp fabric needs fine cloth: at 10 mm chiffon reads 57 percent on the drape test, at 5 mm 46, beside silk and taffeta where its bending length puts it.
- The sample T-shirt's sleeves bunch at the armhole while walking, and its armhole seams open about 3 mm on either solver.
- CPU speed misses its targets: about 15 to 22 ms per frame at 676 vertices (target 8 ms) and 150 to 260 ms at 5,000 (target 50 ms) on a shared two-core machine; the 30k vertex shirt at 30 fps is unmeasured.
- The Quality preset's self contact was unstable on sewn cloth and a recorded walk showed cloth crossing itself in most frames at v0.15.0; work on both was in progress at the audit, so check `CHANGELOG.md` for the current state.
- GPU: wind direction, layered contact, self contact and real-hardware speed were open; no GPU was available for the 30 fps and 3 mm checks.
- Untangle is an opt-in pass: `sim_settings` with `untangle` `normal` or `flipped` (default `off`) separates intersecting pairs that began intersecting this frame along the triangle normal, by at most 2 mm per vertex per frame, never moving seam-near or pinned vertices; pairs of different layers are always handled, with the higher layer outside for `normal` and inside for `flipped`. It did not reliably cut the pairs on a T-shirt walk (84 to 37 on a hard walk, 23 to 65 on a gentler one), so it stays off by default and zero pairs is not reached.
- Refit ended 0.0 mm inside the target body on the drafted T-shirt at v0.22.0; see [[3D-Editing]].
- Contact bands of tight panels ([[Pattern-Drafting]]) soften on the CPU solvers only; the GPU path reads the band material as ordinary cloth. Tight tubes need the `final` or `quality` preset: on `fast`, `light` and `normal` a tube under tension pushed through the leg in about a second. A settled stocking still showed one local strain peak of several hundred percent (mean about 43).

## Contract for new solver work

Measure before and after with the examples in `native/crates/ffb-sim/examples/`; report penetration, seam gap and self intersections, not only speed. Keep wasm builds free of rayon and threads.
