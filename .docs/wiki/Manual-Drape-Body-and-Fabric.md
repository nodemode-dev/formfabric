# Drape, Body and Fabric

A drape needs three things: a body to dress, a fabric for each panel, and the panels placed around the body. Then the simulation pulls the seams together and lets the cloth fall. The Body, Fabric and Drape menus hold each part. The developer detail is on [[Bodies-and-Placement]], [[Fabrics]] and [[Draping-and-the-Solver]].

## Body

| Menu row | What it does |
| --- | --- |
| Add Body | a library body: MPFB2 Female or MPFB2 Male, and with their packs the Blender and MHR bodies |
| Import Body | a body from an OBJ, glTF, GLB or FBX file (FBX in the desktop app); clothing meshes can be left out by name |
| Remove Body, Show Body | remove or hide a body |
| Body Collision | the collision skin's offset in millimetres |
| Body Editor | reshape a body to target measurements |
| Pose Body | a named pose (rest, A, T) or joint by joint |
| Measure Body | standard measurements from the posed body |
| Body Colours, Skeleton, Bodies | the body's colours, its skeleton, the bodies in the project and the library |
| Placement Volume, Placement Point, Placement Points, Default Placement Volumes | the volumes around the body and the named points panels are placed on |
| Body Panel | the Body panel |

## Fabric

| Menu row | What it does |
| --- | --- |
| Fabric Presets | FormFabric's own presets, with physical values (some are provisional until measured data is found; see [[Fabrics]]) |
| Fabrics, New Fabric, Edit Fabric, Duplicate Fabric, Copy Fabric, Delete Fabric, Order Fabrics, Merge Fabrics | the garment's fabrics |
| Assign Fabric, Set Default Fabric | which fabric each panel uses |
| Fabric Lab | turn bench measurements (weight, thickness, bending) into a fabric |
| Drape Test | the BS 5058 Cusick drape test on a fabric: drape coefficient, folds and outline |
| Export Fabric, Import Fabric | `.ffab` files |
| New Colorway, Edit Colorway, Delete Colorway, Activate Colorway | colour sets across fabrics |

## Drape

| Menu row | Key | What it does |
| --- | --- | --- |
| Simulate | Space | start the simulation, or stop it |
| Start simulation, Stop simulation, Step simulation, Reset simulation | | the same in steps; Reset puts every panel back |
| Simulation settings, Simulation state | | the solver and quality preset; what it is doing |
| Build Mesh | | triangulate the panels for simulation |
| Place Panel | | put a panel on a Placement Point |
| Place Panel in 3D, Reset Arrangement, Reset Placement | | exact placement; back to flat |
| Fold place | Shift+D | fold a panel before draping |
| Add pin, Remove pin, Clear pins | | pin cloth points in 3D |
| Pin (Box) | Shift+X | pin every point inside a box |
| Pin (Lasso) | Shift+L | pin every point inside a lasso |
| Grab, Pinch | Shift+C (Pinch) | pull cloth while it runs |
| Body tape | Shift+K | hold a panel point to the body |
| Wind | | directional or radial wind |
| Fit shell, Fit shell state | | a smooth surface over the body for a cleaner fit |
| Apply drape | | keep the draped shape as one undo step |
| Refit | | move the draped garment to another body without opening a seam |
| Compare solvers, Cloth positions | | for checking the solver |
| Bend Folds as Drawn | | let the folds of a project saved before version 0.68 bend by their angles |

## The toolbar of the 3D View

One row holds everything for the 3D View, in four groups. Where the view is narrow, words give way to icons, the cloth tools fold into one menu, and what still does not fit is under the three dots.

| Group | What is in it |
| --- | --- |
| Drape | Drape, Step and Reset; the drape setting (Fast, Light, Normal, Quality, Final); Apply; wind, refit and solver settings |
| Cloth tools | Pin, Pin (Box), Pin (Lasso), Remove every pin, Pinch, Fold, Body tape |
| View | Display (shading, lighting, statistics), Views (Front to Frame all, and your saved views), Maps, Measure, Stage |
| Output | Capture, and Export with the schematic drawing and FormShot |

- Drag the dots at its left end to move the toolbar. Near the top or the bottom edge it settles there. Double-click the dots to put it back. With the dots focused, the arrow keys and Home do the same.
- Preferences, Viewport, 3D View toolbar sets whether it sits at the top or the bottom of the view.
- A small dot on the drape setting means there is something to know: open it to read what. It shows when the design has pleats and the setting is too light to hold them, when values in Preferences, Drape differ from the setting, and when folds still bend as before version 0.68.

## Change the pattern while the garment is on

You can go on drafting with the garment draped, side by side in the split view. Move a point, lengthen a hem, add a point or change the particle distance: the garment stays on the body and takes on the new shape, also while the simulation runs. Press Simulate to let it settle. Undo brings back the pattern from before, still draped.

Cut Panel works the same way. Both pieces stay on the body and keep the seams they had; only the cut itself is open. Sew it with a Segment Seam if the two should hold together. Tacks, pins, pleat stitches and notches of the cut panel are removed.

## Pleats and older projects

- Light and Fast let cloth pass through itself, so pleats slip and the garment rides up. When a design has pleats, FormFabric says so and offers Normal.
- A project saved before version 0.68 drapes with its folds and pleats as they were then: a fold line at 180 pulls shut and pleats stay open. FormFabric says so when you open it. Bend as drawn turns every fold over to its angle, as one undo step; giving a single fold a new angle turns over that one.

## Steps: drape a hand-drafted garment

1. Body, Add Body, MPFB2 Female.
2. Fabric, New Fabric from a preset; Assign Fabric to the panels.
3. Drape, Place Panel for each panel (front panels to front points, back to back).
4. Press Space. Watch the seams close; press Space again to stop.
5. If cloth snags, Drape, Reset simulation and place again.

Preferences, Drape holds the drape setting, substeps per frame, collision thickness and gravity; they apply as you change them. Substeps and thickness show in grey what the setting brings. A number you type stays on top of any setting until you clear the field. The GPU solver is opt-in and experimental, and not on Android ([[Draping-and-the-Solver]]).

## Related

[[User-Manual]] · [[Manual-Sew-and-Trims]] · [[Manual-Animate-and-Output]]
