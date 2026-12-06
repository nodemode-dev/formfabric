import math
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "python"))

from formfabric.assist import AssistError, call  # noqa: E402

INCH = 2.54


def size(**args):
    return call("assist_size", args)


def test_a_bust_of_92_cm_is_a_womens_m_as_the_chart_on_the_assistant_page_says():
    answer = size(category="women_tops", chest=92)
    assert answer["size"] == "M"
    assert answer["body"]["bust"] == "88 cm to 94 cm"


def test_the_same_body_measured_in_inches_gets_the_same_size():
    in_cm = size(category="men_bottoms", waist=86, hip=100)
    in_inches = size(category="men_bottoms", waist=86 / INCH, hip=100 / INCH, unit="in")
    assert in_inches["size"] == in_cm["size"] == "M"


def test_near_the_top_of_a_size_the_next_size_is_named_and_a_relaxed_fit_takes_it():
    regular = size(category="women_tops", chest=93)
    relaxed = size(category="women_tops", chest=93, fit="relaxed")
    assert (regular["size"], regular["between"]) == ("M", "L")
    assert relaxed["size"] == "L"


def test_a_dress_follows_the_largest_of_bust_waist_and_hip():
    answer = size(category="women_dresses", chest=86, waist=68, hip=104)
    assert answer["size"] == "L"
    assert answer["decided_by"] == "hip"


def test_height_and_weight_alone_give_an_estimate_that_says_it_is_one():
    answer = size(category="men_tops", height=180, weight=82)
    assert answer["basis"] == "estimated"
    assert any("tape measure" in n for n in answer["notes"])


def test_no_measurement_at_all_is_refused_with_what_to_give():
    with pytest.raises(AssistError, match="height and weight"):
        size(category="women_bottoms")


def test_a_child_of_122_cm_is_a_seven_year_size():
    answer = size(category="kids", height=122)
    assert answer["size"] == "7Y"
    assert answer["labels"]["EU"] == "122"


def test_every_one_of_the_78_charts_has_a_label_for_every_size():
    listed = call("assist_catalogue", {"list": "sizes"})
    charts = 0
    for category in listed["categories"]:
        for system in listed["systems"]:
            rows = call("assist_size_chart", {"category": category["id"], "system": system["id"]})["rows"]
            assert len(rows) == (13 if category["id"] == "kids" else 10)
            assert all(r["label"].strip() for r in rows)
            charts += 1
    assert charts == 78


def test_summer_fabrics_breathe_and_snow_fabrics_are_warm():
    summer = call("assist_fabric", {"text": "summer"})["picks"]
    snow = call("assist_fabric", {"text": "snow"})["picks"]
    assert all(p["breathability"] >= 4 and p["warmth"] <= 2 for p in summer)
    assert all(p["warmth"] >= 4 for p in snow)


def test_a_low_budget_puts_low_cost_fabrics_first():
    picks = call("assist_fabric", {"text": "wedding guest", "budget": "low"})["picks"]
    assert picks[0]["cost"] == "low"
    assert all(p["fits_filters"] == (p["cost"] == "low") for p in picks)


def test_a_use_nobody_described_gets_suggestions_instead_of_picks():
    answer = call("assist_fabric", {"text": "zzqx"})
    assert answer["picks"] == [] and answer["suggestions"]


def test_every_garment_has_a_plan_with_pieces_steps_and_fabric_to_buy():
    garments = call("assist_catalogue", {"list": "garments"})["garments"]
    assert len(garments) == 52
    for g in garments:
        plan = call("assist_pattern", {"garment": g["id"]})
        assert plan["garment"] == g["id"]
        assert plan["pieces"] and all(p["cut_width"] > 0 and p["cut_height"] > 0 for p in plan["pieces"])
        assert len(plan["steps"]) >= 3
        assert plan["yardage"]["buy_metres"] > 0


def test_a_circle_skirt_piece_is_the_waist_radius_plus_the_length_as_the_assistant_page_says():
    plan = call("assist_pattern", {"garment": "circle skirt", "waist": 70, "length": 60, "fit": "regular", "seam_allowance": 1.5})
    half = next(p for p in plan["pieces"] if p["name"] == "Skirt half")
    expected = (70 + 4) / (2 * math.pi) + 60 + 2 + 2 * 1.5
    assert half["cut_width"] == pytest.approx(expected, abs=0.06)
    assert half["fold"] is True and half["count"] == 2


def test_a_wider_fabric_never_needs_more_length():
    for garment in ("shirt", "jeans", "a_line_skirt", "kurta", "lehenga", "hoodie", "saree_blouse", "slip_dress"):
        narrow = call("assist_yardage", {"garment": garment, "fabric_width": 110})["yardage"]["buy_metres"]
        wide = call("assist_yardage", {"garment": garment, "fabric_width": 150})["yardage"]["buy_metres"]
        assert wide <= narrow, garment


def test_a_larger_size_never_needs_less_fabric():
    for garment in ("tshirt", "trousers", "shift_dress", "blazer"):
        small = call("assist_yardage", {"garment": garment, "size": "S"})["yardage"]["buy_metres"]
        large = call("assist_yardage", {"garment": garment, "size": "XL"})["yardage"]["buy_metres"]
        assert large >= small, garment


def test_a_request_in_words_is_read_for_garment_size_and_fabric_width():
    plan = call("assist_pattern", {"garment": "make a saree blouse in size L, 110 cm wide"})
    assert (plan["garment"], plan["size"], plan["yardage"]["fabric_width"]) == ("saree_blouse", "L", "110 cm")


def test_each_draft_rectangle_is_its_cutting_piece_in_millimetres():
    plan = call("assist_pattern", {"garment": "a line skirt"})
    assert len(plan["draft"]) == len(plan["pieces"])
    for piece, rect in zip(plan["pieces"], plan["draft"]):
        assert rect["width"] == pytest.approx(piece["cut_width"] * 10 * (2 if piece["fold"] else 1), abs=1)
        assert rect["height"] == pytest.approx(piece["cut_height"] * 10, abs=1)
        assert rect["y"] <= -rect["height"] + 0.5
