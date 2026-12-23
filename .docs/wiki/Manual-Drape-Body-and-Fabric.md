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

## Steps: drape a hand-drafted garment

1. Body, Add Body, MPFB2 Female.
2. Fabric, New Fabric from a preset; Assign Fabric to the panels.
3. Drape, Place Panel for each panel (front panels to front points, back to back).
4. Press Space. Watch the seams close; press Space again to stop.
5. If cloth snags, Drape, Reset simulation and place again.

Preferences, Drape holds substeps per frame, gravity and collision thickness; they apply as you change them. The GPU solver is opt-in and experimental, and not on Android ([[Draping-and-the-Solver]]).

## Related

[[User-Manual]] · [[Manual-Sew-and-Trims]] · [[Manual-Animate-and-Output]]
