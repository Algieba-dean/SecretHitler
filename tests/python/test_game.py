from typing import Any

import pytest
from hypothesis import given
from hypothesis import strategies as st

from game_python import new_game


def test_opening_is_private():
    game = new_game(5, seed=2**64 - 1)
    assert game.seed() == 2**64 - 1
    assert game.opening() == new_game(5, seed=game.seed()).opening()
    view = game.observe(0)
    assert set(view) == {"seat", "public", "known_roles", "history", "hand"}
    assert view["seat"] == 0
    assert view["public"]["phase"] == "Nomination"
    assert view["known_roles"][0] == game.opening()["roles"][0]
    view["history"].append("fake")
    assert game.observe(0)["history"] == []


def test_tie_reveals_together_in_seat_order():

    opening = {
        "roles": ["Hitler", "Fascist"] + ["Liberal"] * 4,
        "deck": ["Liberal"] * 6 + ["Fascist"] * 11,
        "president": 5,
    }
    game = new_game(6, group="A", rules=1, seed=7, opening=opening)
    assert game.observe(3)["known_roles"] == [None, None, None, "Liberal", None, None]
    assert game.legal_actions(5) == [{"Nominate": i} for i in range(5)]
    with pytest.raises(ValueError, match="^IllegalAction$"):
        game.step(5, {"Nominate": 5})
    assert game.step(5, {"Nominate": 1})["public"]["phase"] == {"Voting": 1}
    waiting = game.observe(3)
    assert waiting["history"] == [{"Nominated": {"president": 5, "chancellor": 1}}]
    for seat, vote in [(5, "Yes"), (0, "No"), (1, "Yes"), (4, "No"), (2, "No")]:
        assert game.step(seat, {"Vote": vote})["history"][-1] == {"Voted": vote}
        with pytest.raises(ValueError, match="^IllegalAction$"):
            game.step(seat, {"Vote": "No"})
        assert game.observe(3) == waiting
        assert game.legal_actions(3) == [{"Vote": "Yes"}, {"Vote": "No"}]
    result = game.step(3, {"Vote": "Yes"})
    assert result["public"]["tracker"] == 1
    assert result["public"]["president"] == 0
    for seat in range(6):
        assert game.observe(seat)["history"][-1] == {
            "Revealed": {
                "votes": [
                    [0, "No"],
                    [1, "Yes"],
                    [2, "No"],
                    [3, "Yes"],
                    [4, "No"],
                    [5, "Yes"],
                ],
                "elected": False,
            }
        }


def test_foreign_types_never_become_valid_inputs():

    class Index:
        def __index__(self):
            return 0

    class Number(int):
        pass

    class Name(str):
        pass

    class Data(dict):
        pass

    game = new_game(5, seed=7)
    seat = game.opening()["president"]
    target = (seat + 1) % 5
    before = game.observe(seat)
    invalid_values: list[Any] = [True, Number(1), Index(), 1.0, -1, 2**64]
    for malformed in invalid_values:
        with pytest.raises(ValueError):
            game.observe(malformed)
        with pytest.raises(ValueError):
            new_game(5, seed=malformed)
    malformed_actions: list[Any] = [
        Data(Nominate=target),
        {"Nominate": Number(target)},
        {Name("Nominate"): target},
        {"Nominate": True},
        {"Nominate": Index()},
    ]
    for action in malformed_actions:
        with pytest.raises(ValueError):
            game.step(seat, action)
        assert game.observe(seat) == before
    for extra in ({"other": 1}, {"roles": tuple(game.opening()["roles"])}):
        with pytest.raises(ValueError):
            new_game(5, opening=game.opening() | extra)
    with pytest.raises(ValueError):
        new_game(5, group=Name("A"))
    game.step(seat, {"Nominate": target})
    with pytest.raises(ValueError):
        game.step(seat, {"Vote": {"Yes": None}})
    from game_python import load_record, run_batch

    with pytest.raises(ValueError, match="^InvalidInput$"):
        load_record(Name(game.record()))
    with pytest.raises(ValueError, match="^InvalidInput$"):
        run_batch(players=5, games=1, mode=Name("summary"))
    with pytest.raises(ValueError, match="^InvalidInput$"):
        run_batch({"a": {Name("players"): 5}})
    with pytest.raises(ValueError, match="^InvalidInput$"):
        run_batch(Data(a={"players": 5}))


@given(players=st.integers(5, 10), seed=st.integers(0, 2**64 - 1))
def test_unanimous_election_ignores_illegal_steps(players: int, seed: int):
    game = new_game(players, seed=seed)
    clean = new_game(players, seed=seed)
    president = game.opening()["president"]
    target = (president + 1) % players
    with pytest.raises(ValueError, match="^IllegalAction$"):
        game.step(target, {"Nominate": president})
    for g in (game, clean):
        g.step(president, {"Nominate": target})
    for seat in range(players):
        assert game.observe(seat) == clean.observe(seat)
        assert game.legal_actions(seat) == [{"Vote": "Yes"}, {"Vote": "No"}]
        with pytest.raises(ValueError, match="^IllegalAction$"):
            game.step(seat, {"Nominate": target})
        assert game.step(seat, {"Vote": "Yes"}) == clean.step(seat, {"Vote": "Yes"})
    for seat in range(players):
        view = game.observe(seat)
        assert view == clean.observe(seat)
        assert view["public"]["phase"] == "PresidentDiscard"
        assert view["public"]["last_government"] == {
            "president": president,
            "chancellor": target,
        }


def fifth_hand(win: bool):
    blue, red = "Liberal", "Fascist"
    opening = {
        "president": 4,
        "roles": ["Hitler", "Fascist", blue, blue, blue],
        "deck": [blue, red, red] * 4
        + ([blue, red, red, blue, red] if win else [red, red, red, blue, blue]),
    }
    game = new_game(5, opening=opening, seed=7)
    for p, c in [(4, 1), (0, 2), (1, 3), (2, 4), (3, 0)]:
        game.step(p, {"Nominate": c})
        for i in range(5):
            game.step(i, {"Vote": "Yes"})
        assert len(game.observe(p)["hand"]) == 3
        assert game.observe(c)["hand"] == []
        game.step(p, {"Discard": red})
        if c:
            game.step(c, {"Discard": red})
    return game


def test_fifth_blue_ends_without_reshuffle():
    game = fifth_hand(True)
    assert not game.is_terminal()
    assert game.outcome() is None
    outcome = {"winner": "Liberal", "reason": "FiveLiberal"}
    assert game.step(0, {"Discard": "Fascist"})["history"][-1] == {"Ended": outcome}
    assert game.is_terminal()
    assert game.outcome() == outcome
    assert game.shuffles() == []
    assert game.policies()["draw"] == ["Liberal", "Fascist"]


def test_short_draw_pile_recycles_only_the_remaining_cards():
    game = fifth_hand(False)
    blue, red = "Liberal", "Fascist"
    order = [red, blue, red, blue] + [red] * 8
    before = game.observe(0)
    with pytest.raises(ValueError, match="^Shuffle$"):
        game.step_with_shuffle(0, {"Discard": red}, [red] * 12)
    assert game.observe(0) == before
    assert game.shuffles() == []
    view = game.step_with_shuffle(0, {"Discard": red}, order)
    assert view["history"][-2:] == [{"Enacted": red}, "Shuffled"]
    assert game.policies()["draw"] == order
    assert game.shuffles() == [order]


def test_snapshot_restores_hand_and_shuffle_for_independent_controllers():
    from game_python import restore

    game = fifth_hand(False)
    checkpoint = game.snapshot()
    assert checkpoint["position"] == game.position() == 39
    other = restore(checkpoint)
    fork = other.fork()
    assert other.observe(0)["hand"] == ["Fascist", "Fascist"]
    order = ["Liberal"] * 2 + ["Fascist"] * 10
    fork.step_with_shuffle(0, {"Discard": "Fascist"}, order)
    assert restore(fork.snapshot()).shuffles() == [order]
    assert game.shuffles() == other.shuffles() == []
    for g in (game, other):
        g.step(0, {"Discard": "Fascist"})
    assert game.shuffles() == other.shuffles()
    for seat in range(5):
        assert game.observe(seat) == other.observe(seat)
    with pytest.raises(ValueError, match="snapshot position 39"):
        restore(checkpoint | {"version": 2})
    checkpoint["game"]["policies"]["hand"] = []
    with pytest.raises(ValueError, match="snapshot position 39"):
        restore(checkpoint)
    assert game.position() == 40
