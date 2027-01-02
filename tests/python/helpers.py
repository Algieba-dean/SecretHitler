"""Shared black-box helpers for Python acceptance tests."""

from typing import Any

import pytest

from game_python import Game, new_game

RED, BLUE = "Fascist", "Liberal"
type Action = str | dict[str, Any]

QUOTAS = {5: (3, 1), 6: (4, 1), 7: (4, 2), 8: (5, 2), 9: (5, 3), 10: (6, 3)}
BOARDS: dict[int, tuple[str | None, ...]] = {
    5: (None, None, "Peek", "Execute", "Execute"),
    6: (None, None, "Peek", "Execute", "Execute"),
    7: (None, "Investigate", "SpecialElection", "Execute", "Execute"),
    8: (None, "Investigate", "SpecialElection", "Execute", "Execute"),
    9: ("Investigate", "Investigate", "SpecialElection", "Execute", "Execute"),
    10: ("Investigate", "Investigate", "SpecialElection", "Execute", "Execute"),
}


def make_roles(players: int, *, swap: int = 0) -> list[str]:
    fascists = QUOTAS[players][1]
    roles = ["Hitler"] + [RED] * fascists + [BLUE] * (players - fascists - 1)
    roles[0], roles[swap] = roles[swap], roles[0]
    return roles


def make_opening(
    players: int, deck: list[str], *, president: int = 0, swap: int = 0
) -> dict[str, Any]:
    return {
        "president": president,
        "roles": make_roles(players, swap=swap),
        "deck": deck,
    }


def start_game(
    players: int, deck: list[str], *, president: int = 0, swap: int = 0, seed: int = 7
) -> Game:
    return new_game(
        players,
        seed=seed,
        opening=make_opening(players, deck, president=president, swap=swap),
    )


def assert_conserved(game: Game, view: dict[str, Any]) -> None:
    piles = game.policies()
    for color, total in ((RED, 11), (BLUE, 6)):
        assert (
            sum(piles[k].count(color) for k in ("hand", "draw", "discarded"))
            + view["public"][color.lower()]
            == total
        )


def advance(
    game: Game, seat: int, action: Action, order: list[str] | None = None
) -> dict[str, Any]:
    if order is None:
        view = game.step(seat, action)
    else:
        view = game.step_with_shuffle(seat, action, order)
    assert view["legal_actions"] == game.legal_actions(seat)
    assert_conserved(game, view)
    return view


def reject(game: Game, seat: int, action: Action, error: str = "IllegalAction") -> None:
    before = game.snapshot()
    with pytest.raises(ValueError, match=f"^{error}$"):
        game.step(seat, action)
    assert game.snapshot() == before


def cast_votes(
    game: Game,
    players: int,
    president: int,
    chancellor: int,
    yes: bool,
    *,
    dead: set[int] | None = None,
) -> None:
    dead = dead or set()
    advance(game, president, {"Nominate": chancellor})
    for seat in range(players):
        if seat not in dead:
            advance(game, seat, {"Vote": "Yes" if yes else "No"})


def enact_red(game: Game, players: int, president: int, chancellor: int) -> None:
    cast_votes(game, players, president, chancellor, True)
    for seat in (president, chancellor):
        advance(game, seat, {"Discard": RED})


def fifth_hand(win: bool) -> Game:
    deck = [BLUE, RED, RED] * 4 + (
        [BLUE, RED, RED, BLUE, RED] if win else [RED, RED, RED, BLUE, BLUE]
    )
    game = start_game(5, deck, president=4)
    for president, chancellor in [(4, 1), (0, 2), (1, 3), (2, 4), (3, 0)]:
        advance(game, president, {"Nominate": chancellor})
        for seat in range(5):
            advance(game, seat, {"Vote": "Yes"})
        assert len(game.observe(president)["hand"]) == 3
        assert game.observe(chancellor)["hand"] == []
        advance(game, president, {"Discard": RED})
        if chancellor:
            advance(game, chancellor, {"Discard": RED})
    return game


def make_protocol(
    *,
    version: int = 1,
    nomination_rounds: int = 2,
    voting_rounds: int = 4,
    executive_rounds: int = 4,
    legislation_spectator_rounds: int = 1,
    max_messages_per_phase: int | None = None,
    **category_overrides: bool,
) -> dict[str, Any]:
    categories = {
        "policy_claim": True,
        "power_claim": True,
        "identity_claim": True,
        "trust": True,
        "challenge": True,
        "deck_estimate": True,
        "stance": True,
        "proposal": True,
        "inquiry": True,
        "retract": True,
    }
    categories.update(category_overrides)
    return {
        "version": version,
        "nomination_rounds": nomination_rounds,
        "voting_rounds": voting_rounds,
        "executive_rounds": executive_rounds,
        "legislation_spectator_rounds": legislation_spectator_rounds,
        "enabled_categories": categories,
        "max_messages_per_phase": max_messages_per_phase,
    }
