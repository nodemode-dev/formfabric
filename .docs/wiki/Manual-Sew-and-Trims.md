# Sew and Trims

Sewing joins panel edges so the simulation pulls them together; trims are what is sewn on or into a garment: buttons, buttonholes, zippers, stitches, edge finishes, imported hardware. Everything here is in the Sew menu. The developer detail is on [[Sewing]] and [[Trims]].

## Seams

| Menu row | Key | What it does |
| --- | --- | --- |
| Segment Seam | | sew one whole segment to another |
| Free Seam | | sew a span of one segment to a span of another |
| Multi Seam | | sew a list of spans to another list as one seam |
| Edit Seam | B | change a seam in the Inspector: its sides, direction, fold |
| Flip Seam | | reverse one side's direction (for a twisted seam) |
| Delete Seam | | remove seams |
| Seam List | | every seam with both sides' lengths and the mismatch |
| Seam Check | | the seams whose sides differ by more than a tolerance |
| Seam Bindings | | how many solver bindings the seams make |
| Auto Seam | | proposes seams from the notches on the panels |
| Rip Seam, Mend Seam | | open seams in the simulation without deleting them; close them again |
| Add Tack, Delete Tack | | a temporary point-to-point hold |
| Pleats | | knife or box pleats on a panel |
| Gather | | gather one side onto the other at a ratio |
| Make Quilt | | a lining layer behind a panel, quilted along its lines |

### Steps: sew two panels

1. Switch to the Sew tab.
2. Click a segment, then its partner. The seam appears with its two sides.
3. Press B to edit it in the Inspector if it is twisted (Flip Seam) or the wrong span.
4. Sew, Seam Check before draping: a seam much longer on one side gathers or pulls.

## Hardware and finishes

| Menu row | Key | What it does |
| --- | --- | --- |
| Add Button | Shift+B | a button of a button style at a point inside a panel |
| Add Buttonhole | Shift+H | a buttonhole |
| Fasten Button | Shift+F | fasten a button to a buttonhole; they hold together in the simulation |
| Move Hardware | Shift+A | move a button, buttonhole or trim |
| Delete Hardware | | remove them |
| New Accessory, Edit Accessory, Delete Accessory | | a button, snap, buckle, clasp, ring or ornament as a real solid, ready-made or your own |
| Add Accessory | | put one on a panel |
| Add Row of Accessories | | a row in even steps, such as shirt buttons, with the matching buttonholes |
| Fasten Accessories | | hold two halves together, such as a snap or a hook and its eye |
| Add Zipper | Shift+Z | a zipper between two sides |
| Set Zipper | | how far it is closed, or its style |
| Delete Zipper | | remove it |
| Add Stitch | Shift+S | a topstitch or puckering line along spans |
| Set Stitch, Delete Stitch | | change or remove it |
| Add Fray | | a frayed edge or seam, for rendering |
| Add Edge Finish | Shift+E | piping, binding, elastic and other finishes along spans |
| Set Edge Finish, Delete Edge Finish | | change or remove one |
| Import Trim | | an OBJ or FBX file as a rigid trim glued to a panel point |
| Trim Debug | | what the simulation reads from the trims (read only) |

Styles for buttons, buttonholes, zippers, topstitch and puckering are made in the Pattern menu (Create Style, Update Style) and shared through the library. Sew, Trims Panel opens the panel that lists the trims.

## Steps: a button or clasp of your own

1. Sew, Trims Panel, Accessories. Choose the ready-made one that is closest.
2. Drag the preview to turn it. Set the width, the finish and the color.
3. Under Parts, open a part to change its sizes, or pick a shape and press the plus to add one.
4. Place on a panel, then click the panel in the pattern. Save to library keeps it for other garments.

Zips are changed in the same panel: pick the zipper under Styles, then its teeth, pull, finish, teeth color and tape color.

## Related

[[User-Manual]] · [[Manual-Pattern]] · [[Manual-Drape-Body-and-Fabric]] · [[Sewing]] · [[Trims]]
