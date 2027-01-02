import json
import subprocess
import sys
from pathlib import Path

import pytest

import game_python


def write_session(path: Path):
    blue, red = "Liberal", "Fascist"
    opening = {
        "president": 4,
        "roles": ["Hitler", "Fascist", blue, blue, blue],
        "deck": [blue, red, red] * 4 + [red, red, red, blue, blue],
    }
    game = game_python.new_game(5, opening=opening, seed=7)

    def capture():
        print(json.dumps([game.observe(i) for i in range(5)]))

    capture()
    for p, c in [(4, 1), (0, 2), (1, 3), (2, 4), (3, 0), (4, 1)]:
        game.step(p, {"Nominate": c})
        capture()
        for seat in range(5):
            game.step(seat, {"Vote": "Yes"})
            capture()
        game.step(p, {"Discard": red})
        capture()
        if p == 3:
            order = [blue, red, blue] + [red] * 9
            game.step_with_shuffle(c, {"Discard": red}, order)
        else:
            game.step(c, {"Discard": blue if game.shuffles() else red})
        capture()
    path.write_text(game.record(), encoding="utf-8")


if __name__ == "__main__":
    write_session(Path(sys.argv[1]))


def test_record_replays_after_writer_exits(tmp_path: Path):
    path = tmp_path / "对局.jsonl"
    traces = subprocess.check_output(
        [sys.executable, __file__, str(path)], text=True
    ).splitlines()
    replay = game_python.load_record(path.read_text(encoding="utf-8"))
    assert replay.position() == 48
    assert len(traces) == 49
    for position, line in enumerate(traces):
        for game in (replay.at(position), replay.from_start(position)):
            assert [game.observe(i) for i in range(5)] == json.loads(line)
            assert game.outcome() == (
                {"winner": "Liberal", "reason": "FiveLiberal"}
                if position == 48
                else None
            )
    vote = replay.at(2)
    assert vote.observe(0)["history"][-1] == {"Voted": "Yes"}
    assert vote.observe(1)["history"] == [
        {"Nominated": {"president": 4, "chancellor": 1}}
    ]
    assert replay.at(39).observe(0)["hand"] == ["Fascist"] * 2
    assert (
        replay.at(40).policies()["draw"]
        == ["Liberal", "Fascist", "Liberal"] + ["Fascist"] * 9
    )
    branch = replay.at(46).fork()
    branch.step(4, {"Discard": "Liberal"})
    assert branch.observe(1)["hand"] == ["Liberal", "Fascist"]
    assert replay.at(47).observe(1)["hand"] == ["Liberal"] * 2


def test_summary_cannot_be_loaded_and_corruption_has_a_position():
    game = game_python.new_game(5, seed=1)
    p = game.opening()["president"]
    game.step(p, {"Nominate": (p + 1) % 5})
    summary = game.summary()
    assert summary == {
        "kind": "summary",
        "replayable": False,
        "length": 1,
        "outcome": None,
    }
    with pytest.raises(ValueError, match="position 0.*summary"):
        game_python.load_record(json.dumps(summary))
    with pytest.raises(ValueError, match="position 1"):
        game_python.load_record(game.record().splitlines()[0] + "\n{")
    with pytest.raises(ValueError, match="position 2"):
        game_python.load_record(game.record()).at(2)
