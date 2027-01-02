import pytest

from game_python import new_game


@pytest.mark.parametrize("n", range(5, 11))
def test_chaos_skips_powers_but_sixth_red_still_ends_game(n: int):
    red, blue = "Fascist", "Liberal"
    roles = ["Hitler"] + [red] * ((n - 3) // 2)
    opening = {
        "president": n - 1,
        "roles": roles + [blue] * (n - len(roles)),
        "deck": [red] * 11 + [blue] * 6,
    }
    game = new_game(n, opening=opening, seed=7)
    for i in range(18):
        game.step((n - 1 + i) % n, {"Nominate": i % n})
        for seat in range(n):
            game.step(seat, {"Vote": "No"})
        view = game.observe(0)
        state = view["public"]
        assert state["tracker"] == (i + 1) % 3
        assert state["fascist"] == (i + 1) // 3
        assert len(game.policies()["draw"]) == 17 - (i + 1) // 3
        if i < 17:
            assert state["phase"] == "Nomination"
            assert state["president"] == i % n
            assert game.outcome() is None
    outcome = {"winner": red, "reason": "SixFascist"}
    assert game.outcome() == outcome
    for seat in range(n):
        assert game.observe(seat)["history"][-2:] == [
            {"Enacted": red},
            {"Ended": outcome},
        ]
        assert game.legal_actions(seat) == []
