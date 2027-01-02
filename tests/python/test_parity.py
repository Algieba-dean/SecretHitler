"""Run hand-worked A scripts through the native Rust and Python controllers."""

import json
import subprocess
from typing import Any

import pytest

from game_python import load_record, new_game, restore

RED, BLUE = "Fascist", "Liberal"
type Move = tuple[int, str | dict[str, Any], list[str] | None]


def script(n: int) -> list[Move]:
    moves: list[Move] = []
    living = list(range(n))

    def elect(p: int, c: int):
        moves.append((p, {"Nominate": c}, None))
        for seat in living:
            moves.append((seat, {"Vote": "No" if seat == 1 else "Yes"}, None))
        moves.append((p, {"Discard": BLUE}, None))

    # Five BRR hands. After policy five, six of each color remain.
    # Seat 1 sends seat 5 to a special election, then rotation resumes at 2.
    last_two = [(2, 4), (3, 1)] if n <= 6 else [(5, 4), (2, 1)]
    for index, (p, c) in enumerate([(n - 1, 1), (0, 2), (1, 3), *last_two], 1):
        elect(p, c)
        order = [BLUE, RED, RED] * 3 + [BLUE] * 3 if index == 5 else None
        moves.append((c, {"Discard": RED}, order))
        if index == 1 and n >= 9:
            moves.append((p, {"Investigate": 2}, None))
        if index == 2 and n >= 7:
            moves.append((p, {"Investigate": 4}, None))
        if index == 3:
            moves.append((p, "Peek" if n <= 6 else {"SpecialElection": 5}, None))
        if index >= 4:
            target = 4 if index == 4 else {5: 1, 6: 2}.get(n, 3)
            moves.append((p, {"Execute": target}, None))
            living.remove(target)

    # After two executions, government eligibility depends on survivors.
    governments = {
        5: [(0, 2), (2, 3)],
        6: [(5, 3), (0, 1)],
    }.get(n, [(5, 6), (6, 1)])
    for (p, c), response in zip(governments, ["AcceptVeto", "RejectVeto"], strict=True):
        elect(p, c)
        moves.append((c, "RequestVeto", None))
        moves.append((p, response, None))
    moves.append((governments[-1][1], {"Discard": RED}, None))
    return moves


@pytest.mark.parametrize("n", range(5, 11))
def test_every_a_action_matches_rust_and_restored_views(n: int):
    roles = ["Hitler"] + [RED] * ((n - 3) // 2)
    opening = {
        "president": n - 1,
        "roles": roles + [BLUE] * (n - len(roles)),
        "deck": [BLUE, RED, RED] * 5 + [RED, BLUE],
    }
    moves = script(n)
    config = {"players": n, "seed": 7, "opening": opening, "rules": 1, "group": "A"}
    native = json.loads(
        subprocess.check_output(
            [
                "cargo",
                "run",
                "--quiet",
                "--locked",
                "-p",
                "game-core",
                "--example",
                "trace",
            ],
            input=json.dumps([config, moves]).encode(),
        )
    )
    replay = load_record(native["record"])
    assert replay.position() == len(moves)
    game = new_game(n, seed=7, opening=opening)
    for position in range(len(moves) + 1):
        if position:
            actor, action, shuffle = moves[position - 1]
            if shuffle:
                result = game.step_with_shuffle(actor, action, shuffle)
            else:
                result = game.step(actor, action)
            assert result == native["views"][position][actor][0]
        expected = (
            {"winner": RED, "reason": "SixFascist"} if position == len(moves) else None
        )
        for state in (
            game,
            restore(game.snapshot()),
            replay.at(position),
            replay.from_start(position),
        ):
            assert state.outcome() == expected
            assert state.is_terminal() == (expected is not None)
            for seat in range(n):
                observed = [state.observe(seat), state.legal_actions(seat)]
                assert observed == native["views"][position][seat], (position, seat)
        if position == 2:
            assert game.observe(0)["history"][-1] == {"Voted": "Yes"}
            assert len(game.observe(1)["history"]) == 1
    # Includes event deltas for every seat, actual shuffle and periodic snapshots.
    assert game.record() == native["record"]
