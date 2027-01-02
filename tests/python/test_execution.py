import pytest

from game_python import load_record, new_game, restore


def test_execution_preserves_hidden_roles_and_survivor_ballots_on_replay():
    red, blue = "Fascist", "Liberal"
    views = []
    for target, other in [(red, blue), (blue, red)]:
        opening = {
            "president": 5,
            "roles": ["Hitler", other, blue, target, blue, blue],
            "deck": [blue, red, red] * 5 + [blue, red],
        }
        game = new_game(6, opening=opening, seed=7)
        for p, c in [(5, 1), (0, 2), (1, 3), (2, 4)]:
            game.step(p, {"Nominate": c})
            for seat in range(6):
                game.step(seat, {"Vote": "Yes"})
            game.step(p, {"Discard": blue})
            game.step(c, {"Discard": red})
            if p == 1:
                game.step(1, "Peek")

        branch = restore(game.snapshot()).fork()
        branch.step(2, {"Execute": 0})
        assert branch.outcome() == {"winner": "Liberal", "reason": "HitlerExecuted"}
        assert game.opening()["roles"][3] == target
        view = game.step(2, {"Execute": 3})
        assert view["history"][-1] == {"Executed": 3}
        assert view["public"]["executed"] == [3]
        views.append(view)
        assert game.legal_actions(4) == [{"Nominate": i} for i in [0, 1, 2, 5]]
        game.step(4, {"Nominate": 2})
        for i in [0, 1, 2]:
            game.step(i, {"Vote": "Yes"})
        replay = load_record(game.record())
        for controller in (restore(game.snapshot()), replay.at(game.position()), game):
            assert controller.legal_actions(3) == []
            with pytest.raises(ValueError, match="IllegalAction"):
                controller.step(3, {"Vote": "Yes"})
            controller.step(4, {"Vote": "No"})
            assert (
                controller.step(5, {"Vote": "No"})["public"]["phase"]
                == "PresidentDiscard"
            )
    assert views[0] == views[1]
