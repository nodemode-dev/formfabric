---
name: formfabric-assist
description: Answers sizing, fabric and sewing-plan questions with the formfabric assistant tools (assist_size, assist_size_chart, assist_fabric, assist_pattern, assist_yardage, assist_catalogue). Use whenever someone asks what size they are, wants a size converted between countries (US, UK, EU, India, Japan, China, Korea and more) or a size chart, asks which fabric suits a season, occasion, activity or garment, wants a pattern, cutting list, sewing steps or notions for a garment such as a saree blouse, kurta, lehenga, jeans or hoodie, asks how much fabric to buy, or wants those pieces drafted into the open formfabric garment. Also for the command line forms ./formfabric assist and python manual-cmd/main.py. Not for drawing or editing panels point by point, draping or simulation (use formfabric-modeling), and not for changing formfabric's own code (use formfabric-harness).
license: Apache-2.0
---

# The formfabric assistant

The assistant answers four kinds of question from built-in tables and arithmetic. It never changes the garment by itself. Every tool is read-only and works even when the formfabric engine is not built.

| Tool | Answers |
| --- | --- |
| `assist_size` | A size from body measurements, with its label in 13 size systems, the body ranges of that size, a between-sizes note and length advice |
| `assist_size_chart` | A whole chart: one of 6 categories in one of 13 systems |
| `assist_fabric` | Ranked fabrics for a use in plain words (79 uses, 69 fabrics), with weight, stretch, drape, breathability, warmth, care, cost, sustainability and the formfabric fabric preset |
| `assist_pattern` | A sewing plan for one of 52 garments: cutting rectangles, fabric to buy, notions, stitches, ordered steps, difficulty, hours, and draft rectangles in mm |
| `assist_yardage` | Only the fabric to buy, in metres and yards, for a fabric width |
| `assist_catalogue` | The ids the other tools accept: categories, systems, uses, fabrics, garments |

## Choosing the tool

1. A person who gives measurements or asks "what size" gets `assist_size`. Pick the category from the garment: `women_tops`, `women_bottoms`, `women_dresses`, `men_tops`, `men_bottoms` or `kids`. Pass `unit: "in"` when they speak in inches.
2. "Convert UK 12 to US" or "show me the chart" gets `assist_size_chart` for the category, then read across the row. Name the system they asked about.
3. Any "what fabric" question gets `assist_fabric` with their words as `text`. Add `budget`, `care`, `stretch`, `drape` or `eco` only when they said so.
4. "Make", "sew", "pattern for", "cutting list" or "steps" gets `assist_pattern`. Put the whole request in `garment`; the tool reads a size letter, a fit word, a fabric name and a fabric width such as "110 cm wide" out of it.
5. "How much fabric" gets `assist_yardage`.
6. When an id is unclear, call `assist_catalogue` once rather than guessing.

## Measurements

- Chest means the fullest part of the chest or bust, waist the natural waist, hip the fullest part of the hip, all in the chosen unit.
- Weight is in kilograms and is used only when no chest, waist or hip is given. Say plainly that the result is then an estimate and that a tape measure is better.
- Children are sized by height; give the chest too when it is known.
- Fit is `slim`, `regular` or `relaxed`. It decides which way a between-sizes answer goes.

## Drafting the plan into the garment

`assist_pattern` returns `draft`: one rectangle per piece, in millimetres, laid out side by side below the origin, with names such as `Front (cut 2)`. To put them in the open garment:

1. Tell the person this adds one panel per piece and that each needs their approval in the window.
2. Call `pattern_rectangle` once per entry with its `x`, `y`, `width`, `height` and `name`.
3. Call `pattern_get` to confirm the count.

The rectangles are bounding boxes with seam allowance, not shaped pieces. Say so, and offer to shape them with the formfabric-modeling skill.

To simulate the recommended fabric, the `preset` of a fabric pick is a formfabric preset id for `fabric_create`.

## Saying it right

- Repeat the notes the tools return; they carry the caveats (brand charts differ, the estimate is generous, lining is counted separately).
- Never add a confidence figure or a percentage the tool did not give.
- The tools answer in English. Translate the answer for the person when they write in another language, but keep size labels and fabric names as given.
- On a refusal (`bad_args`), the message names the field and the allowed range; fix the argument and call again once.

## Without MCP

When the tools are not connected, run the same assistant from the formfabric folder and read the JSON:

```bash
./formfabric assist size --category men_tops --chest 40 --unit in --json
./formfabric assist chart --category kids --system UK
./formfabric assist fabric monsoon office kurta --budget low --json
./formfabric assist pattern make a saree blouse in size L 110 cm wide --json
./formfabric assist yardage circle skirt --fabric-width 150
python manual-cmd/main.py
```

`formfabric.bat assist` does the same on Windows, and `python -m formfabric assist` does it wherever the `python` folder is on the path. With no command the assistant opens a numbered menu.
