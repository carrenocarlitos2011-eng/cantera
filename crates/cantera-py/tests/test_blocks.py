import json
import subprocess
import sys
import zipfile

import cantera as c
from cantera import mcp


def test_find_blocks_ranked():
    assert c.find_blocks("minecraft:oak_stairs")[0] == "minecraft:oak_stairs"


def test_find_blocks_family():
    assert c.find_blocks("", family="stone")
    assert all(c.block_info(x)["family"] == "stone" for x in c.find_blocks("", family="stone", limit=10))


def test_block_info_source_family_default():
    info = c.block_info("oak_stairs")
    assert info["source"] == "bundled" and info["family"] == "wood"
    assert info["default_state"].startswith("minecraft:oak_stairs[")


def test_unknown_block_suggests():
    for typo, expected in [("oak_stair", "oak_stairs"), ("stone_brick", "stone_bricks"), ("glas", "glass")]:
        try:
            c.block_info(typo)
        except c.BlockError as e:
            assert "did you mean" in str(e) and expected in str(e)
        else:
            assert False, typo


def test_world_set_bad_name_suggests():
    try:
        c.World().set((0, 0, 0), "oak_stair")
    except c.BlockError as e:
        assert "did you mean" in str(e) and "oak_stairs" in str(e)
    else:
        assert False


def test_invalid_property_lists_valid_values():
    try:
        c.World().set((0, 0, 0), "oak_stairs[facing=up]")
    except c.BlockError as e:
        assert "east" in str(e) and "west" in str(e)
    else:
        assert False


def test_mcp_blocks_tool_search_and_name():
    session = mcp.Session()
    result, bad = mcp.call(session, "blocks", {"query": "oak_stairs"})
    assert not bad and "minecraft:oak_stairs" in result[0]["text"]
    result, bad = mcp.call(session, "blocks", {"name": "oak_stairs"})
    assert not bad and json.loads(result[0]["text"])["properties"]


def test_mcp_tools_list_includes_blocks():
    assert any(t["name"] == "blocks" for t in mcp.TOOLS)


def test_guide_mentions_use_client_and_blocks():
    guide = c.guide().lower()
    assert "use_client" in guide and "blocks" in guide and "color" in guide


def test_use_client_adds_new_block(tmp_path):
    jar = tmp_path / "new.jar"
    with zipfile.ZipFile(jar, "w") as z:
        z.writestr("version.json", json.dumps({"id": "26.3", "world_version": 4900}))
        z.writestr("assets/minecraft/blockstates/test_only_widget.json", '{"variants":{"":{"model":"block/test"}}}')
    check = (
        "import cantera as c,sys; c.use_client(sys.argv[1]); "
        "assert 'minecraft:test_only_widget' in c.find_blocks('test_only_widget'); "
        "assert c.block_info('test_only_widget')['source']=='client'"
    )
    subprocess.run([sys.executable, "-c", check, str(jar)], check=True)
