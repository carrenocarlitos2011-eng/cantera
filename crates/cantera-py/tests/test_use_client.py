"""Runtime client catalogs from small hand-written archives."""

import json
import zipfile

import pytest

import cantera as c


def make_jar(path):
    with zipfile.ZipFile(path, "w") as jar:
        jar.writestr("version.json", json.dumps({"id": "26.3", "world_version": 4900}))
        jar.writestr(
            "assets/minecraft/blockstates/copper_lantern_new.json",
            '{"variants":{"":{"model":"block/copper_lantern_new"}}}',
        )
        jar.writestr(
            "assets/minecraft/models/block/copper_lantern_new.json",
            '{"textures":{"all":"block/test"},"elements":[{"from":[4,0,4],'
            '"to":[12,12,12],"faces":{"north":{"texture":"#all"}}}]}',
        )


def test_use_client_accepts_jar_block(tmp_path):
    jar = tmp_path / "client.jar"
    make_jar(jar)
    assert c.use_client(str(jar)) > 1198
    world = c.World()
    world.set((0, 0, 0), "copper_lantern_new")
    image = world.render(tmp_path / "out.png", size=(64, 64))
    assert image.png().startswith(b"\x89PNG\r\n\x1a\n")


def test_use_client_accepts_list_and_rejects_missing_archive(tmp_path):
    jar = tmp_path / "client.jar"
    make_jar(jar)
    assert c.use_client([str(jar)], packs=[]) > 1198
    with pytest.raises((ValueError, OSError)):
        c.use_client(str(tmp_path / "missing.jar"))
