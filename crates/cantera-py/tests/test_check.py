"""World.check / describe / fingerprint: what is wrong with a build, in words."""

import sys
from pathlib import Path

import pytest

import cantera as c


def floor(w, n=9):
    w.box((0, 0, 0), (n, 0, n), "stone")


def kinds(report):
    return sorted({i.kind for i in report.issues})


def test_empty_world_is_clean():
    r = c.World().check()
    assert r.ok and len(r) == 0 and not r.issues
    assert str(r) == "check: nothing found"


def test_torch_on_nothing_is_unsupported_with_coordinates():
    w = c.World()
    floor(w)
    w.set((3, 5, 3), "torch")
    r = w.check(floating=False)
    assert not r.ok and kinds(r) == ["unsupported"]
    (issue,) = r.issues
    assert issue.pos == (3, 5, 3) and issue.block == "minecraft:torch"
    assert "(3, 5, 3)" in issue.message and str(issue) == issue.message


def test_supported_things_pass():
    w = c.World()
    floor(w)
    w.set((1, 1, 1), "torch")
    w.set((2, 1, 1), "oak_pressure_plate")
    w.set((3, 1, 1), "red_carpet")
    assert w.check().ok


def test_wall_torch_needs_its_wall():
    w = c.World()
    floor(w)
    w.box((5, 1, 5), (5, 3, 5), "stone")
    w.set((4, 2, 5), "wall_torch[facing=west]")  # leans on the stone at x=5
    w.set((7, 2, 7), "wall_torch[facing=east]")  # leans on nothing
    r = w.check(floating=False)
    assert [i.pos for i in r.issues] == [(7, 2, 7)]


def test_doors_and_beds_need_both_halves():
    w = c.World()
    floor(w)
    w.set((1, 1, 1), "oak_door[half=lower]")
    w.set((3, 1, 1), "oak_door[half=lower]")
    w.set((3, 2, 1), "oak_door[half=upper]")
    w.set((5, 1, 5), "red_bed[facing=south,part=foot]")
    r = w.check(floating=False)
    assert kinds(r) == ["broken_bed", "broken_door"]
    assert r.totals == {"broken_bed": 1, "broken_door": 1}
    assert [i.pos for i in r.issues if i.kind == "broken_door"] == [(1, 1, 1)]


def test_loose_water_flows_but_contained_water_does_not():
    w = c.World()
    floor(w)
    w.set((4, 1, 4), "water")
    assert kinds(w.check(floating=False)) == ["loose_fluid"]
    pool = c.World()
    floor(pool)
    pool.box((2, 1, 2), (6, 1, 6), "stone")
    pool.box((3, 2, 3), (5, 2, 5), "water")
    pool.box((2, 2, 2), (6, 2, 6), "stone", hollow=True)
    assert pool.check(floating=False).ok


def test_floating_group_is_reported_and_ground_connected_is_not():
    w = c.World()
    floor(w)
    w.box((2, 1, 2), (4, 4, 4), "stone")  # touches the ground layer
    w.box((6, 8, 6), (7, 9, 7), "stone")  # in the air
    r = w.check()
    assert kinds(r) == ["floating"]
    assert r.issues[0].pos == (6, 8, 6)
    assert w.check(floating=False).ok


def test_ground_argument_moves_the_ground_layer():
    w = c.World()
    w.box((0, 5, 0), (3, 5, 3), "stone")
    w.box((0, 0, 0), (0, 0, 0), "stone")  # a stray block makes y=0 the lowest layer
    assert not w.check().ok
    assert w.check(ground=5).ok is False  # the stray block now floats
    assert w.check(ground=0).issues[0].pos != (0, 0, 0)


def test_limit_caps_the_list_but_not_the_totals():
    w = c.World()
    floor(w, 20)
    w.set_many(((x, 3, 2), "torch") for x in range(1, 15))
    r = w.check(floating=False, limit=5)
    assert len(r.issues) == 5 and r.totals == {"unsupported": 14} and len(r) == 14
    assert "and 9 more" in str(r)


def test_region_limits_the_search():
    w = c.World()
    floor(w)
    w.set((1, 4, 1), "torch")
    w.set((8, 4, 8), "torch")
    r = w.check(((6, 0, 6), (9, 9, 9)), floating=False)
    assert [i.pos for i in r.issues] == [(8, 4, 8)]


def test_report_is_iterable_and_has_a_readable_repr():
    w = c.World()
    floor(w)
    w.set((4, 4, 4), "torch")
    r = w.check(floating=False)
    assert [i.kind for i in r] == ["unsupported"]
    assert "ok=False" in repr(r) and "unsupported" in repr(next(iter(r)))


def test_bad_arguments_name_the_call():
    w = c.World()
    w.set((0, 0, 0), "stone")
    with pytest.raises(TypeError, match=r"World\.check\(region\)"):
        w.check(region="nope")


def test_describe_is_a_readable_summary():
    w = c.World()
    assert "empty" in w.describe()
    w.box((0, 0, 0), (9, 0, 9), "stone")
    w.box((0, 1, 0), (9, 4, 9), "oak_planks", hollow=True)
    text = w.describe()
    assert "Main blocks:" in text and "stone" in text and "oak_planks" in text
    assert "Layers, from the bottom" in text
    assert w.describe(top=1).count("%") < text.count("%")  # fewer blocks listed


def test_fingerprint_depends_on_content_only():
    a, b = c.World(), c.World()
    a.box((0, 0, 0), (9, 3, 9), "stone")
    b.box((0, 0, 0), (9, 0, 9), "stone")
    assert a.fingerprint() != b.fingerprint()
    b.box((0, 1, 0), (9, 3, 9), "stone")
    assert a.fingerprint() == b.fingerprint()
    assert len(a.fingerprint()) == 16
    int(a.fingerprint(), 16)
    b.set((0, 0, 0), "dirt")
    assert a.fingerprint() != b.fingerprint()
    assert c.World().fingerprint() == "0" * 16


def test_fingerprint_survives_a_template_round_trip():
    house = c.World()
    house.box((0, 0, 0), (4, 3, 4), "oak_planks", hollow=True)
    t = house.copy(((0, 0, 0), (4, 3, 4)))
    w = c.World()
    w.paste(t, (10, 0, 10))
    shifted = c.World()
    shifted.box((10, 0, 10), (14, 3, 14), "oak_planks", hollow=True)
    assert w.fingerprint() == shifted.fingerprint()


@pytest.mark.parametrize("name", ["sand", "gravel", "white_concrete_powder", "anvil"])
def test_falling_blocks_are_reported_with_coordinates(name):
    w = c.World()
    floor(w)
    w.set((3, 5, 3), name)
    r = w.check(floating=False)
    assert kinds(r) == ["falling_block"]
    (issue,) = r.issues
    assert issue.pos == (3, 5, 3) and "(3, 5, 3)" in issue.message
    ok = c.World()
    floor(ok)
    ok.set((3, 1, 3), name)
    assert ok.check(floating=False).ok


def test_scaffolding_reaches_six_blocks_and_loops_fall():
    w = c.World()
    w.box((-2, 0, -2), (12, 0, 2), "stone")
    w.box((0, 1, 0), (0, 5, 0), "scaffolding")
    w.box((1, 5, 0), (6, 5, 0), "scaffolding")
    assert w.check(floating=False).ok
    w.set((7, 5, 0), "scaffolding")
    (issue,) = w.check(floating=False).issues
    assert issue.kind == "falling_block" and issue.pos == (7, 5, 0)

    loop = c.World()
    floor(loop)
    loop.set((3, 8, 3), "scaffolding")
    loop.set((4, 8, 3), "scaffolding")
    assert [i.pos for i in loop.check(floating=False).issues] == [(3, 8, 3), (4, 8, 3)]


def test_gameplay_is_opt_in():
    w = c.World()
    floor(w)
    w.set((4, 1, 4), "oak_door[half=lower,facing=south]")
    w.set((4, 2, 4), "oak_door[half=upper,facing=south]")
    w.set((4, 1, 5), "stone")
    assert w.check(floating=False).ok
    r = w.check(floating=False, gameplay=True)
    assert kinds(r) == ["blocked_access"] and r.issues[0].pos == (4, 1, 4)

    s = c.World()
    floor(s)
    s.set((2, 1, 2), "oak_stairs[facing=north,half=bottom]")
    s.set((2, 3, 2), "stone")
    assert s.check(floating=False).ok
    assert kinds(s.check(floating=False, gameplay=True)) == ["blocked_access"]
    s.set((2, 3, 2), "air")
    s.set((2, 4, 2), "stone")
    assert s.check(floating=False, gameplay=True).ok


def test_gameplay_reports_dark_spawnable_room():
    w = c.World()
    w.box((0, 0, 0), (6, 0, 6), "stone")
    w.box((0, 1, 0), (6, 4, 0), "stone")
    w.box((0, 1, 6), (6, 4, 6), "stone")
    w.box((0, 1, 1), (0, 4, 5), "stone")
    w.box((6, 1, 1), (6, 4, 5), "stone")
    w.box((1, 4, 1), (5, 4, 5), "stone")
    assert w.check(floating=False).ok
    r = w.check(floating=False, gameplay=True)
    assert r.totals["spawnable"] == 1
    assert "spawnable floor cells (light 0)" in r.issues[0].message


def test_gameplay_is_keyword_only():
    with pytest.raises(TypeError):
        c.World().check(None, True, None, True)


def _casa():
    examples = str(Path(__file__).resolve().parent.parent / "examples")
    sys.path.insert(0, examples)
    try:
        import casa
    finally:
        sys.path.remove(examples)
    return casa.build()


def test_slice_text_of_casa_example_is_compact_and_deterministic():
    w = _casa()
    plan = w.slice_text(y=2)
    assert len(plan.splitlines()) < 30
    assert "oak_door" in plan and "oak_planks" in plan and "oak_log" in plan
    assert "Legend:" in plan
    assert plan == _casa().slice_text(y=2)
    elev = w.slice_text(z=3)
    assert elev.startswith("Slice z=3") and "Legend:" in elev
    assert w.slice_text(x=0).startswith("Slice x=0")


def test_slice_text_argument_errors():
    w = c.World()
    w.box((0, 0, 0), (200, 0, 200), "stone")
    with pytest.raises(ValueError, match=r"World\.slice_text"):
        w.slice_text()
    with pytest.raises(ValueError, match=r"World\.slice_text.*exactly one"):
        w.slice_text(y=1, x=2)
    with pytest.raises(ValueError, match=r"World\.slice_text.*128x128"):
        w.slice_text(y=0)
    assert "Legend:" in w.slice_text(0, region=((0, 0, 0), (20, 0, 20)))
