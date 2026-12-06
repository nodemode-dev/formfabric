# Assistant

The formfabric assistant answers four kinds of question: what size someone is, which fabric suits a use, how to make a garment, and how much fabric to buy. It works from tables and arithmetic, needs no engine and no network, and changes nothing until you ask it to draft a plan into the garment.

## Ways in

| Where | How |
| --- | --- |
| The app | Window, Assistant, or the assistant button at the right of the Pattern View bar. Four tabs: Size, Size chart, Fabric and Pattern. Pattern has Draft into garment, which adds one rectangular panel per piece. |
| Terminal | `./formfabric assist` opens a numbered menu; `./formfabric assist size`, `chart`, `fabric`, `pattern`, `yardage` and `list` answer at once. Add `--json` for the full answer. On Windows use `formfabric.bat assist`. |
| Plain Python | `python manual-cmd/main.py` (menu), or one tool: `manual-cmd/size_predictor.py`, `size_chart.py`, `fabric_recommender.py`, `text_to_pattern.py`, `fabric_to_buy.py`. Each takes the same arguments as the terminal command and asks questions when it gets none. They need only Python 3.10 or newer. |
| Python package | `python -m formfabric assist ...`, or `from formfabric.assist import call` and `call("assist_size", {...})`. |
| Agents | MCP tools `assist_size`, `assist_size_chart`, `assist_fabric`, `assist_pattern`, `assist_yardage` and `assist_catalogue`, read-only, listed even when the engine is not built. The `formfabric-assist` skill says how to use them. |
| HTTP | `GET /api/assist` lists what it knows; `POST /api/assist/size`, `chart`, `fabric`, `pattern` and `yardage` take the tool's arguments as JSON. Writes need the window key, like every other route that is not a read. |

## Sizes

Six categories (women's tops, bottoms and dresses, men's tops and bottoms, children) in 13 size systems: international letters, India, United States, United Kingdom, Europe, France, Italy, Japan, China, South Korea, Australia, Brazil and Mexico. That makes 78 charts.

Adult sizes run from XXS to 5XL. The body ranges for the middle sizes:

| Size | Women: bust, waist, hip (cm) | Men: chest, waist, hip (cm) |
| --- | --- | --- |
| S | 84 to 88, 66 to 70, 92 to 96 | 88 to 94, 76 to 82, 90 to 96 |
| M | 88 to 94, 70 to 76, 96 to 102 | 94 to 100, 82 to 88, 96 to 102 |
| L | 94 to 100, 76 to 82, 102 to 108 | 100 to 106, 88 to 94, 102 to 108 |
| XL | 100 to 106, 82 to 88, 108 to 114 | 106 to 112, 94 to 100, 108 to 114 |

Women's M is US 8-10, UK 12-14, EU 38-40, FR 40-42, IT 42-44 and JP 11-13.

- Tops are decided by the chest or bust, bottoms by the larger of waist and hip, dresses by the largest of the three.
- In the top quarter of a size, the answer names the next size up too; a relaxed fit takes the larger one.
- With only height and weight, the answer is an estimate from body mass index and says so.
- Children are sized by height, from 92 cm (2 years) to 164 cm (14 years) in steps of 6 cm. Between two heights the taller size is chosen.

## Fabrics

79 uses (seasons and climates, occasions, work, sport, outerwear, garments and sustainability) and 69 fabrics. Each pick gives the weight in g/m2, stretch, drape, breathability and warmth out of 5, care, cost, sustainability out of 3, and the formfabric fabric preset to simulate it with. Filters: budget (the most you will spend), care (the most care you accept), stretch (the least you need), drape, and eco.

## Sewing plans

52 garments, from a T-shirt to a sherwani, including saree blouse, kurta, kurti, salwar, churidar, anarkali, lehenga, Nehru jacket and dupatta. A plan gives every piece as a cutting rectangle, the notions, the stitches, ordered steps, difficulty and hours.

- Measurements not given come from the size (default M) and height (165 cm for women, 176 cm for men).
- Ease added for the fit: slim 5 cm at the chest and 2 cm at the waist, regular 10 and 4, relaxed 18 and 8.
- A circle skirt is cut as two half circles; each piece's side is the waist radius (waist with ease, divided by 2 pi) plus the skirt length plus 2 cm, plus seam allowance on both edges.
- A request in words is read for the garment, a size letter, a fit, a fabric name and a fabric width such as "110 cm wide".

## Fabric to buy

The pieces are laid on the fabric's width, on the grain, with pieces cut on the fold taking twice their width and bias pieces taking their diagonal footprint. The length used, plus 10 percent and 10 cm, is the amount to buy, in metres and yards. Lining and pocket bags are counted separately. Rectangles do not nest the way shaped pieces do, so the figure is on the generous side.

## Limits

- Answers are in English; the app's labels around them follow your language.
- Brands cut differently; the brand's own chart wins.
- Draft into garment makes rectangles, the bounding box of each piece. Shape them with the pattern tools.
