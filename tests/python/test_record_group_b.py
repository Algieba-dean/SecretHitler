import json
import subprocess
import sys
import zlib
from pathlib import Path
from typing import Any

import pytest

import game_python

GOLDEN_GROUP_A_SNAPSHOT = (
    '{"version":1,"rules":1,"group":"A","position":2,"game":{"actions":'
    '[[4,{"Nominate":1}],[2,{"Vote":"Yes"}]],"shuffles":[],"seed":7,'
    '"opening":{"roles":["Hitler","Fascist","Liberal","Liberal","Liberal"],'
    '"deck":["Liberal","Fascist","Fascist","Liberal","Fascist","Fascist",'
    '"Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Fascist",'
    '"Fascist","Fascist","Liberal","Liberal"],"president":4},'
    '"public":{"phase":{"Voting":1},"outcome":null,"liberal":0,"fascist":0,'
    '"tracker":0,"last_government":null,"players":5,"president":4},'
    '"history":[[{"Nominated":{"president":4,"chancellor":1}}],'
    '[{"Nominated":{"president":4,"chancellor":1}}],'
    '[{"Nominated":{"president":4,"chancellor":1}},{"Voted":"Yes"}],'
    '[{"Nominated":{"president":4,"chancellor":1}}],'
    '[{"Nominated":{"president":4,"chancellor":1}}]],'
    '"policies":{"draw":["Liberal","Fascist","Fascist","Liberal","Fascist",'
    '"Fascist","Liberal","Fascist","Fascist","Liberal","Fascist","Fascist",'
    '"Fascist","Fascist","Fascist","Liberal","Liberal"],"hand":[],'
    '"discarded":[]},"ballots":[null,null,"Yes",null,null],'
    '"special_election_caller":null}}'
)

GOLDEN_GROUP_A_RECORD = (
    '{"kind":"full","version":1,"rules":1,"group":"A","seed":7,'
    '"opening":{"roles":["Hitler","Fascist","Liberal","Liberal","Liberal"],'
    '"deck":["Liberal","Fascist","Fascist","Liberal","Fascist","Fascist",'
    '"Liberal","Fascist","Fascist","Liberal","Fascist","Fascist","Fascist",'
    '"Fascist","Fascist","Liberal","Liberal"],"president":4},'
    '"length":2,"crc32":3160535489}\n'
    '{"position":1,"seat":4,"action":{"Nominate":1},"events":['
    '[{"Nominated":{"president":4,"chancellor":1}}],'
    '[{"Nominated":{"president":4,"chancellor":1}}],'
    '[{"Nominated":{"president":4,"chancellor":1}}],'
    '[{"Nominated":{"president":4,"chancellor":1}}],'
    '[{"Nominated":{"president":4,"chancellor":1}}]],'
    '"outcome":null,"shuffle":null,"crc32":2850022126}\n'
    '{"position":2,"seat":2,"action":{"Vote":"Yes"},"events":'
    '[[],[],[{"Voted":"Yes"}],[],[]],"outcome":null,"shuffle":null,'
    '"crc32":371015695}\n'
)

COMPACT_PROTOCOL: dict[str, Any] = {
    "version": 1,
    "nomination_rounds": 1,
    "voting_rounds": 2,
    "executive_rounds": 2,
    "legislation_spectator_rounds": 1,
    "enabled_categories": {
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
    },
    "max_messages_per_phase": None,
}


def _silence() -> dict[str, Any]:
    return {"body": "Silence", "reply_to": None, "supersedes": None}


def _speech(
    body: Any, reply_to: int | None = None, supersedes: int | None = None
) -> dict[str, Any]:
    return {"body": body, "reply_to": reply_to, "supersedes": supersedes}


def _encode_with_crc(row: dict[str, Any]) -> str:
    payload = {k: v for k, v in row.items() if k != "crc32"}
    body = json.dumps(payload, separators=(",", ":"))
    crc = zlib.crc32(body.encode("utf-8")) & 0xFFFFFFFF
    return f'{body[:-1]},"crc32":{crc}}}'


def _speak_round(game: game_python.Game, order: list[int], capture: Any) -> None:
    for seat in order:
        game.step(seat, {"Speak": _silence()})
        capture()


def write_session(path: Path) -> None:
    blue, red = "Liberal", "Fascist"
    deck = [blue, red, red] * 5 + [blue, red]
    opening = {
        "president": 4,
        "roles": ["Hitler", "Fascist", blue, blue, blue],
        "deck": deck,
    }
    game = game_python.new_game(
        5, group="B", opening=opening, seed=11, protocol=COMPACT_PROTOCOL
    )

    def capture() -> None:
        print(json.dumps([game.observe(i) for i in range(5)]))

    def step(seat: int, action: Any) -> None:
        game.step(seat, action)
        capture()

    capture()
    # Election 1: P=4, C=1 with nested Proposal/Challenge/Trust/DeckEstimate/Refuse,
    # mixed Vote/Wait unrevealed ballot buffer, spectator discussion, and Claim window.
    step(4, {"ChooseDirection": "Clockwise"})
    step(0, {"Speak": _speech({"Trust": {"target": 1, "score": -40}})})
    trust_id = game.observe(0)["public"]["discussion"]["public_id"]
    step(
        1,
        {
            "Speak": _speech(
                {
                    "Proposal": {
                        "kind": {"Suggest": {"to": 4}},
                        "target_action": {
                            "Vote": {"president": 4, "chancellor": 1, "ballot": "Yes"}
                        },
                    }
                },
                reply_to=trust_id,
            )
        },
    )
    prop_id = game.observe(0)["public"]["discussion"]["public_id"]
    step(
        2,
        {
            "Speak": _speech(
                {
                    "Challenge": {
                        "kind": "QuestionClaim",
                        "target": 1,
                        "reference": prop_id,
                        "secondary_reference": None,
                    }
                },
                reply_to=prop_id,
            )
        },
    )
    step(3, {"Speak": _speech({"DeckEstimate": {"liberal_remaining": 5}})})
    step(4, {"Speak": _speech("Refuse")})
    step(4, {"Nominate": 1})

    # Voting window: CounterClockwise, mixed Vote/Wait buffer across round 1 -> 2
    step(4, {"ChooseDirection": "CounterClockwise"})
    _speak_round(game, [3, 2, 1, 0, 4], capture)
    step(0, {"Vote": "Yes"})
    step(1, "Wait")
    step(2, {"Vote": "Yes"})
    step(3, {"Vote": "Yes"})
    step(4, "Wait")
    _speak_round(game, [3, 2, 1, 0, 4], capture)
    step(1, {"Vote": "Yes"})
    step(4, {"Vote": "Yes"})
    # Spectator discussion during PresidentDiscard
    _speak_round(game, [3, 2, 0], capture)
    step(4, {"Discard": blue})
    step(1, {"Discard": red})
    # Claim window: Chancellor (1) then President (4)
    step(
        1,
        {
            "Speak": _speech(
                {
                    "PolicyClaim": {
                        "legislation_id": 1,
                        "role": "Chancellor",
                        "liberals": 0,
                    }
                }
            )
        },
    )
    step(
        4,
        {
            "Speak": _speech(
                {
                    "PolicyClaim": {
                        "legislation_id": 1,
                        "role": "President",
                        "liberals": 1,
                    }
                }
            )
        },
    )

    # Elections 2..4: enact 3 more Fascist policies (Peek at F#3, Execute seat 3 at F#4)
    for p, c, spectators, power in [
        (0, 2, [1, 3, 4], None),
        (1, 3, [2, 4, 0], "Peek"),
        (2, 4, [3, 0, 1], "Execute"),
    ]:
        step(p, {"ChooseDirection": "Clockwise"})
        order = [(p + 1 + i) % 5 for i in range(5)]
        _speak_round(game, order, capture)
        step(p, {"Nominate": c})
        step(p, {"ChooseDirection": "Clockwise"})
        _speak_round(game, order, capture)
        for seat in range(5):
            step(seat, {"Vote": "Yes"})
        _speak_round(game, spectators, capture)
        step(p, {"Discard": blue})
        step(c, {"Discard": red})
        step(c, {"Speak": _silence()})
        step(p, {"Speak": _silence()})
        if power == "Peek":
            step(p, "Peek")
        elif power == "Execute":
            step(p, {"ChooseDirection": "Clockwise"})
            _speak_round(game, order, capture)
            step(p, {"Execute": 3})

    # Election 5: P=4 (3 executed), C=2 (Liberal, not Hitler=0) -> reshuffle on F#5
    step(4, {"ChooseDirection": "Clockwise"})
    _speak_round(game, [0, 1, 2, 4], capture)
    step(4, {"Nominate": 2})
    step(4, {"ChooseDirection": "Clockwise"})
    _speak_round(game, [0, 1, 2, 4], capture)
    for seat in [0, 1, 2, 4]:
        step(seat, {"Vote": "Yes"})
    _speak_round(game, [0, 1], capture)
    step(4, {"Discard": blue})
    shuffle_order = [blue] * 6 + [red] * 6
    game.step_with_shuffle(2, {"Discard": red}, shuffle_order)
    capture()
    step(2, {"Speak": _silence()})
    step(4, {"Speak": _silence()})

    path.write_text(game.record(), encoding="utf-8")


if __name__ == "__main__":
    write_session(Path(sys.argv[1]))


def test_group_a_v1_golden_backward_compatibility() -> None:
    snap = json.loads(GOLDEN_GROUP_A_SNAPSHOT)
    restored = game_python.restore(snap)
    replay = game_python.load_record(GOLDEN_GROUP_A_RECORD)
    replayed = replay.at(2)
    for seat in range(5):
        obs = replayed.observe(seat)
        assert obs == restored.observe(seat)
        assert "discussion" not in obs["public"]
        assert "speech_options" not in obs
    for key in ('"protocol"', '"public_id"', '"election"', '"discussion"'):
        assert key not in GOLDEN_GROUP_A_SNAPSHOT
        assert key not in GOLDEN_GROUP_A_RECORD
    assert replayed.record() == GOLDEN_GROUP_A_RECORD


def test_group_b_record_replays_cross_process(tmp_path: Path) -> None:
    path = tmp_path / "group_b.jsonl"
    traces = subprocess.check_output(
        [sys.executable, __file__, str(path)], text=True
    ).splitlines()
    raw = path.read_text(encoding="utf-8")
    lines = [json.loads(line) for line in raw.splitlines()]
    assert lines[0]["version"] == 2
    assert lines[0]["group"] == "B"
    assert lines[0]["protocol"] == COMPACT_PROTOCOL
    for row in lines[1:]:
        assert isinstance(row["public_id"], int)
        assert isinstance(row["election"], int)
    assert lines[32]["snapshot"]["version"] == 2
    assert lines[32]["snapshot"]["group"] == "B"

    replay = game_python.load_record(raw)
    assert replay.position() == len(traces) - 1
    assert replay.position() > 64

    saw_claim = False
    saw_buffered_vote = False
    saw_spectator = False
    for position, line in enumerate(traces):
        expected = json.loads(line)
        for g in (replay.at(position), replay.from_start(position)):
            assert [g.observe(i) for i in range(5)] == expected
        disc = expected[0]["public"]["discussion"]
        if disc["subphase"] == "Claim":
            saw_claim = True
        if (
            isinstance(expected[0]["public"]["phase"], dict)
            and "Voting" in expected[0]["public"]["phase"]
            and disc["subphase"] == "Speak"
            and disc["round"] == 2
        ):
            saw_buffered_vote = True
        if (
            expected[0]["public"]["phase"] == "PresidentDiscard"
            and disc["subphase"] == "Speak"
        ):
            saw_spectator = True

    assert saw_claim and saw_buffered_vote and saw_spectator

    # Deeply nested snapshot restore() succeeds and matches live game
    end_game = replay.at(replay.position())
    snap = end_game.snapshot()
    assert snap["version"] == 2
    assert snap["group"] == "B"
    assert snap["protocol"] == COMPACT_PROTOCOL
    restored = game_python.restore(snap)
    for seat in range(5):
        assert restored.observe(seat) == end_game.observe(seat)

    # Snapshot version / group / protocol mismatch diagnostics
    pos = snap["position"]
    for bad in (
        snap | {"version": 1},
        snap | {"group": "A"},
        snap | {"protocol": None},
        {k: v for k, v in snap.items() if k != "protocol"},
    ):
        with pytest.raises(ValueError, match=f"snapshot position {pos}"):
            game_python.restore(bad)

    # Record header / frame tamper diagnostics with recomputed CRC32
    raw_lines = raw.splitlines()
    bad_header = dict(lines[0], version=1)
    with pytest.raises(ValueError, match="record position 0"):
        game_python.load_record(
            "\n".join([_encode_with_crc(bad_header)] + raw_lines[1:])
        )

    bad_frame = dict(lines[2], public_id=99999)
    with pytest.raises(ValueError, match="record position 2"):
        game_python.load_record(
            "\n".join(
                [raw_lines[0], raw_lines[1], _encode_with_crc(bad_frame)]
                + raw_lines[3:]
            )
        )

    # Fork isolation in Python at mid-discussion and mid-unrevealed-ballot-buffer
    mid_speak = replay.at(2)
    b1, b2 = mid_speak.fork(), mid_speak.fork()
    b1.step(1, {"Speak": _speech({"Trust": {"target": 0, "score": 50}})})
    b2.step(1, {"Speak": _silence()})
    assert b1.observe(0)["history"] != b2.observe(0)["history"]
    assert len(mid_speak.observe(0)["history"]) + 1 == len(b1.observe(0)["history"])

    buf_pos = next(
        pos
        for pos in range(replay.position())
        if isinstance(replay.at(pos).observe(0)["public"]["phase"], dict)
        and "Voting" in replay.at(pos).observe(0)["public"]["phase"]
        and replay.at(pos).observe(0)["public"]["discussion"]["subphase"] == "ActOrWait"
        and "Wait" in replay.at(pos).legal_actions(1)
    )
    buf = replay.at(buf_pos)
    v1, v2 = buf.fork(), buf.fork()
    v1.step(1, {"Vote": "No"})
    v2.step(1, "Wait")
    assert v1.observe(2) == v2.observe(2)
    assert v1.observe(1)["history"] != v2.observe(1)["history"]
