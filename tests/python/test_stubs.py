"""Verify game_python.pyi declarations and explicit None keyword handling."""

import ast
from pathlib import Path

import game_python

STUB_PATH = Path(__file__).resolve().parents[2] / "game_python.pyi"


def test_stub_symbols_and_methods_exist_at_runtime() -> None:
    tree = ast.parse(STUB_PATH.read_text(encoding="utf-8"))
    for node in tree.body:
        if isinstance(node, ast.FunctionDef):
            assert callable(getattr(game_python, node.name)), node.name
        elif isinstance(node, ast.ClassDef):
            runtime_cls = getattr(game_python, node.name)
            for item in node.body:
                if isinstance(item, ast.FunctionDef):
                    assert callable(getattr(runtime_cls, item.name)), (
                        f"{node.name}.{item.name}"
                    )


def test_nullable_parameters_accept_explicit_none() -> None:
    g = game_python.new_game(5, seed=None, opening=None, protocol=None)
    assert isinstance(g.seed(), int)

    gb = game_python.new_game(5, group="B", seed=None, opening=None, protocol=None)
    assert gb.observe(0)["public"]["discussion"]["max_rounds"] == 2

    run_game, policy_seed, anomaly = game_python.run_random(
        5, seed=None, opening=None, protocol=None, policy_seed=None, max_steps=None
    )
    assert isinstance(policy_seed, int)
    assert anomaly is None and run_game.is_terminal()

    compact = game_python.run_batch(players=5, games=2, workers=None)
    assert compact["anomalies"] == {}
    assert set(compact["results"]) == {"0", "1"}

    compact_b = game_python.run_batch(
        players=5, games=1, workers=None, group="B", protocol=None
    )
    assert compact_b["anomalies"] == {}
    assert set(compact_b["results"]) == {"0"}

    keyed = game_python.run_batch(
        {
            "a": {
                "players": 5,
                "seed": None,
                "opening": None,
                "policy_seed": None,
                "max_steps": None,
            },
            "b": {
                "players": 5,
                "group": "B",
                "protocol": None,
                "seed": None,
                "opening": None,
                "policy_seed": None,
                "max_steps": None,
            },
        },
        workers=None,
    )
    assert keyed["anomalies"] == {}
    assert set(keyed["results"]) == {"a", "b"}
