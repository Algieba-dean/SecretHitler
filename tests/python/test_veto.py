import pytest

from game_python import Game, new_game, restore


def election(game: Game, n: int, vote: str) -> tuple[int, int]:
    p = game.observe(0)["public"]["president"]
    c = next(
        a["Nominate"]
        for a in game.legal_actions(p)
        if isinstance(a, dict) and a["Nominate"] != 0
    )
    game.step(p, {"Nominate": c})
    for s in range(n):
        game.step(s, {"Vote": vote})
    return p, c


@pytest.mark.parametrize("n", range(5, 11))
def test_veto_response_survives_restore_and_fork(n: int):
    red, blue = "Fascist", "Liberal"
    roles = ["Hitler"] + [red] * ((n - 3) // 2)
    opening = {
        "president": n - 1,
        "roles": roles + [blue] * (n - len(roles)),
        "deck": [red] * 5 + [red, red, blue] * 3 + [blue] * 3,
    }
    game = new_game(n, opening=opening, seed=7)
    for _ in range(15):
        election(game, n, "No")
    p, c = election(game, n, "Yes")
    game.step(p, {"Discard": red})
    game.step(c, "RequestVeto")
    checkpoint = game.snapshot()
    restored = restore(checkpoint)
    assert restored.legal_actions(p) == ["AcceptVeto", "RejectVeto"]
    assert restored.observe(c)["hand"] == [blue, red]
    branch = restored.fork()
    branch.step(p, "RejectVeto")
    with pytest.raises(ValueError, match="IllegalAction"):
        branch.step(c, "RequestVeto")
    assert branch.step(c, {"Discard": red})["public"]["liberal"] == 1
    assert restored.snapshot() == checkpoint
    for controller in (game, restored):
        view = controller.step(p, "AcceptVeto")
        assert view["public"]["tracker"] == 1
        assert view["history"][-2:] == ["VetoRequested", "VetoAccepted"]
        assert controller.policies()["hand"] == []
    assert restored.snapshot() == game.snapshot()
