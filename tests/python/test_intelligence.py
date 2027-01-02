import pytest

from game_python import Game, new_game, restore


def enact_red(game: Game, n: int, p: int, c: int):
    game.step(p, {"Nominate": c})
    for i in range(n):
        game.step(i, {"Vote": "Yes"})
    for seat in (p, c):
        game.step(seat, {"Discard": "Fascist"})


def test_investigation_exposes_target_but_only_president_gets_party():
    game = new_game(
        9,
        seed=7,
        opening={
            "roles": ["Hitler"] + ["Fascist"] * 3 + ["Liberal"] * 5,
            "president": 8,
            "deck": ["Fascist"] * 11 + ["Liberal"] * 6,
        },
    )
    enact_red(game, 9, 8, 1)
    action = {"Investigate": 2}
    assert action in game.legal_actions(8)
    view = game.step(8, action)
    assert view["history"][-2:] == [{"Investigated": 2}, {"PartyRevealed": "Fascist"}]
    assert game.observe(0)["history"][-1] == {"Investigated": 2}
    enact_red(game, 9, 0, 2)
    assert action not in game.legal_actions(0)
    with pytest.raises(ValueError, match="^IllegalAction$"):
        game.step(0, action)
    assert game.step(0, {"Investigate": 4})["history"][-1] == {
        "PartyRevealed": "Liberal"
    }


@pytest.mark.parametrize("n", [5, 6])
def test_private_peek_matches_following_draw(n: int):
    game = new_game(
        n,
        seed=7,
        opening={
            "roles": ["Hitler", "Fascist"] + ["Liberal"] * (n - 2),
            "president": n - 1,
            "deck": ["Fascist"] * 11 + ["Liberal"] * 6,
        },
    )
    for p, c in [(n - 1, 1), (0, 2), (1, 3)]:
        enact_red(game, n, p, c)
    assert game.legal_actions(1) == ["Peek"]
    with pytest.raises(ValueError, match="^IllegalAction$"):
        game.step(0, "Peek")
    expected = ["Fascist", "Fascist", "Liberal"]
    assert game.step(1, "Peek")["history"][-1] == {"Peeked": expected}
    assert {"Peeked": expected} not in game.observe(0)["history"]
    game.step(2, {"Nominate": 4})
    for i in range(n):
        game.step(i, {"Vote": "Yes"})
    assert game.observe(2)["hand"] == expected


@pytest.mark.parametrize("n", range(7, 11))
def test_special_election_allows_previous_chancellor_as_president(n: int):
    fascists = 2 if n <= 8 else 3
    game = new_game(
        n,
        seed=7,
        opening={
            "roles": ["Hitler"]
            + ["Fascist"] * fascists
            + ["Liberal"] * (n - 1 - fascists),
            "president": n - 1,
            "deck": ["Fascist"] * 11 + ["Liberal"] * 6,
        },
    )
    enact_red(game, n, n - 1, 1)
    if n >= 9:
        game.step(n - 1, {"Investigate": 2})
    enact_red(game, n, 0, 2)
    game.step(0, {"Investigate": 4})
    enact_red(game, n, 1, 3)
    assert game.legal_actions(1) == [{"SpecialElection": s} for s in range(n) if s != 1]
    with pytest.raises(ValueError, match="^IllegalAction$"):
        game.step(1, {"SpecialElection": 1})
    game.step(1, {"SpecialElection": 3})
    for s in range(n):
        view = game.observe(s)
        assert view["public"]["president"] == 3
        assert view["history"][-1] == {
            "SpecialElectionCalled": {"president": 1, "target": 3}
        }
    with pytest.raises(ValueError, match="^IllegalAction$"):
        game.step(3, {"Nominate": 1})
    game.step(3, {"Nominate": 4})
    game.step(0, {"Vote": "No"})
    resumed = restore(game.snapshot())
    alternate = resumed.fork()
    for s in range(1, n):
        game.step(s, {"Vote": "No"})
        resumed.step(s, {"Vote": "No"})
        alternate.step(s, {"Vote": "Yes"})
    assert alternate.observe(3)["public"]["phase"] == "PresidentDiscard"
    for seat in (3, 4):
        alternate.step(seat, {"Discard": "Fascist"})
    for s in range(n):
        assert resumed.observe(s) == game.observe(s)
    for branch in (game, resumed, alternate):
        assert branch.observe(2)["public"]["president"] == 2
