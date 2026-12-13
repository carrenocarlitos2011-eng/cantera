"""World.connect: fences, walls, panes and stairs read their neighbours."""

import cantera as c


def state(w, p, key):
    name = w.get(p).name if hasattr(w.get(p), "name") else str(w.get(p))
    return dict(kv.split("=") for kv in name.partition("[")[2].rstrip("]").split(",") if kv).get(key)


def fence_ring(w, x0=0, z0=0):
    for a, b in [((0, 0), (4, 0)), ((0, 4), (4, 4)), ((0, 0), (0, 4)), ((4, 0), (4, 4))]:
        w.box((x0 + a[0], 0, z0 + a[1]), (x0 + b[0], 0, z0 + b[1]), "oak_fence")


def test_fence_ring_connects_and_is_idempotent():
    w = c.World()
    fence_ring(w)
    assert w.connect() > 0
    assert state(w, (0, 0, 0), "east") == "true" and state(w, (0, 0, 0), "west") == "false"
    assert state(w, (2, 0, 0), "east") == "true" and state(w, (2, 0, 0), "south") == "false"
    assert w.connect() == 0


def test_hip_roof_corners():
    w = c.World()
    for i in range(1, 4):
        w.set((i, 0, 0), "oak_stairs[facing=south]")
        w.set((i, 0, 4), "oak_stairs[facing=north]")
        w.set((0, 0, i), "oak_stairs[facing=east]")
        w.set((4, 0, i), "oak_stairs[facing=west]")
    for p, f in [((0, 0, 0), "east"), ((4, 0, 0), "south"), ((4, 0, 4), "west"), ((0, 0, 4), "north")]:
        w.set(p, f"oak_stairs[facing={f}]")
    assert w.connect() == 4
    assert state(w, (0, 0, 0), "shape") == "outer_right"
    assert state(w, (2, 0, 0), "shape") in (None, "straight")


def test_region_limits_connect():
    w = c.World()
    w.box((0, 0, 0), (40, 0, 0), "oak_fence")
    w.connect(((0, 0, 0), (20, 0, 0)))
    assert state(w, (10, 0, 0), "east") == "true" and state(w, (30, 0, 0), "east") is None
    assert w.connect() > 0 and state(w, (30, 0, 0), "east") == "true"


def test_connect_commutes_with_paste():
    def courtyard():
        w = c.World()
        fence_ring(w)
        for i in range(4):
            w.set((10 + i, 0, 0), "spruce_stairs[facing=south]")
        w.set((10, 0, 1), "spruce_stairs[facing=east]")
        w.box((0, 0, 8), (4, 0, 8), "cobblestone_wall")
        return w

    for kwargs in ({"rotate": 90}, {"rotate": 270, "mirror": "x"}):
        a = courtyard()
        a.connect()
        t = a.copy(a.bounds)
        b = c.World()
        b.paste(t, (3, 0, 3), **kwargs)

        u = courtyard()
        t2 = u.copy(u.bounds)
        d = c.World()
        d.paste(t2, (3, 0, 3), **kwargs)
        d.connect()
        assert b.fingerprint() == d.fingerprint(), kwargs
