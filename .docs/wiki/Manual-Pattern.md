# Pattern

The Pattern workspace is where panels are drawn and shaped in 2D, in millimetres with x to the right and y up. The Pattern menu holds the drawing tools first, then every other pattern command. The developer detail is on [[Pattern-Drafting]].

## Drawing panels

| Menu row | What it does |
| --- | --- |
| Draw Panel | a panel from outline points you click; points can be corners or curves |
| Rectangle | a rectangle from a corner, a width and a height |
| Ellipse | an ellipse from its centre and radii |
| Inner Shape | a line, polyline, polygon, rectangle or ellipse inside a panel |
| Inner Line | an open line inside a panel, for folds, darts and references |
| Spiral, Trace, Unfold | a spiral strip; a new panel traced from a closed inner shape; a half panel mirrored into a whole one |

## Editing panels

| Menu row | Key | What it does |
| --- | --- | --- |
| Transform | A | mirror, scale, rotate and move whole panels about a pivot |
| Move Point | Z | move one point, or several together |
| Curvature | | bend a segment into a curve by the bulge of its middle; 0 straightens it |
| Split Line, Add Point, Delete Point | | split a segment, add a point on it, or remove one |
| Point Kind | | make a point a corner, a curve, or a symmetric curve |
| Smooth Corners | | round corners with an arc |
| Edit Handle | | set a point's curve handles |
| Duplicate | Ctrl+D | copy panels with their inner shapes |
| Delete Panels | Delete | remove panels |
| Rename Panel | F2 | give a panel a new name |
| Panel Properties | | particle distance, layer, pressure, grain direction, position, rotation |
| Measure, Segment Lengths | | lengths, perimeter, area; every segment's length |

## Shaping

| Menu row | What it does |
| --- | --- |
| Seam Allowance | a seam allowance width per panel, with corner styles |
| Offset Outline | the outline moved out or in by a distance |
| Add Notch, Edit Notch, Delete Notch | notches on the outline |
| Grain Line | the grain arrow from two points or an angle |
| Inner Shape Properties | an inner shape's role (shape, fold, dart, reference) and fold angle |
| Match Length | make a run of segments as long as others |
| Dart | cut a dart into the outline |
| Slash and Spread | cut a panel along a line and turn one side |
| Make Another Size, Make a Size Run, Size Chart | the garment in another letter size or to a person's girths, or several sizes at once as project files ([[Pattern-Drafting]]) |
| Mirror Edit, Instances, Unlink | linked mirror copies and repeated copies that follow the original; make one independent again |
| Panel state | freeze, disable, stiffen or hold panels in the simulation |
| Add style line, Edit style line, Remove style line | lines drawn on a panel that show in 3D |
| Create Style, Update Style, Copy Style, Merge Styles, Delete Style | named styles for buttons, buttonholes, zippers, topstitch and puckering |
| Add Print (Shift+I), Set Print, Delete Print | an image placed on a panel |
| New Component, Insert Component, Swap Component, Join Components, Check Component Swap, Remove Component | modular parts of a garment ([[Manual-Library-and-Assistants]]) |

## Steps: a skirt panel with a dart

1. Pattern, Rectangle: a waist-to-hem rectangle.
2. Pattern, Curvature on the hem to curve it.
3. Pattern, Dart on the waist segment, with the width and length.
4. Pattern, Seam Allowance: 10 mm.
5. Edit, Duplicate (Ctrl+D) and Pattern, Transform (A), mirror, for the other half.

## Helpers

- View, Snap to Grid, Snap to Points, Snap to Edges; the grid size is in Preferences, Pattern.
- View, Millimetres, Centimetres or Inches changes only how lengths show; they are kept in millimetres.
- Edit, Undo (Ctrl+Z) undoes a whole drag as one step.
- Import DXF and Export DXF, found with Edit, Search commands... (Ctrl+K), exchange patterns with other pattern software, AAMA included.

## Related

[[User-Manual]] · [[Manual-Sew-and-Trims]] · [[Pattern-Drafting]]
