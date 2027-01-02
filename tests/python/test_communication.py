"""Black-box acceptance tests for Group B protocol & Nomination discussion window."""

from typing import Any, cast

import pytest

from game_python import new_game


def _protocol(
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


def _speak_round(
    game: Any,
    order: list[int],
    body: str = "Silence",
) -> None:
    speech = {"body": body, "reply_to": None, "supersedes": None}
    for seat in order:
        disc = game.observe(seat)["public"]["discussion"]
        assert disc["subphase"] == "Speak"
        assert disc["speaker"] == seat
        prev_id = disc["public_id"]
        n = game.observe(seat)["public"]["players"]
        for other in range(n):
            assert game.legal_actions(other) == []
            obs = game.observe(other)
            assert obs["legal_actions"] == []
            if other == seat:
                assert obs["speech_options"] == {
                    "silence": True,
                    "refuse": True,
                    "reply_to_ids": [],
                    "supersedes_ids": [],
                }
            else:
                assert obs.get("speech_options") is None
                with pytest.raises(ValueError, match="^IllegalAction$"):
                    game.step(other, {"Speak": speech})
        # Reject non-None references in #45
        with pytest.raises(ValueError, match="^IllegalAction$"):
            game.step(
                seat,
                {"Speak": {"body": body, "reply_to": prev_id, "supersedes": None}},
            )
        with pytest.raises(ValueError, match="^IllegalAction$"):
            game.step(
                seat,
                {"Speak": {"body": body, "reply_to": None, "supersedes": prev_id}},
            )
        obs = game.step(seat, {"Speak": speech})
        assert obs["public"]["discussion"]["public_id"] == prev_id + 1
        assert obs["history"][-1] == {
            "Spoken": {
                "public_id": prev_id + 1,
                "seat": seat,
                "election": disc["election"],
                "speech": speech,
            }
        }
    disc = game.observe(order[0])["public"]["discussion"]
    assert disc["subphase"] == "ActOrWait"
    assert disc["speaker"] is None


def test_group_b_protocol_config_and_validation() -> None:
    # Default protocol=None uses standard (2:4:4)
    g = new_game(5, group="B", protocol=None, seed=7)
    disc = g.observe(0)["public"]["discussion"]
    assert disc == {
        "public_id": 0,
        "election": 1,
        "legislation_id": 0,
        "subphase": "ChooseDirection",
        "round": 1,
        "max_rounds": 2,
        "direction": None,
        "speaker": None,
        "claim_role": None,
    }
    assert g.observe(0).get("speech_options") is None

    # Group A accepts protocol=None and keeps keys omitted
    ga = new_game(5, group="A", protocol=None, seed=7)
    va = ga.observe(0)
    assert set(va) == {
        "seat",
        "public",
        "known_roles",
        "history",
        "hand",
        "legal_actions",
    }
    assert "discussion" not in va["public"]

    # Group A rejects explicit protocol
    with pytest.raises(ValueError, match="^Protocol$"):
        new_game(5, group="A", protocol=_protocol())

    # Custom ablation & message cap
    custom = _protocol(
        nomination_rounds=3,
        voting_rounds=6,
        executive_rounds=6,
        legislation_spectator_rounds=2,
        max_messages_per_phase=12,
        trust=False,
        retract=False,
    )
    gc = new_game(7, group="B", protocol=custom, seed=11)
    assert gc.observe(0)["public"]["discussion"]["max_rounds"] == 3

    # Invalid versions and budgets rejected without silent fallback
    for bad in (
        _protocol(version=0),
        _protocol(version=2),
        _protocol(nomination_rounds=0),
        _protocol(voting_rounds=0),
        _protocol(executive_rounds=0),
        _protocol(max_messages_per_phase=0),
    ):
        with pytest.raises(ValueError, match="^Protocol$"):
            new_game(5, group="B", protocol=bad, seed=1)

    # Strict input validation rejects negative ints on unsigned fields, bools, floats, subclasses
    class Number(int):
        pass

    for bad_field in (
        _protocol(version=-1),
        _protocol(nomination_rounds=cast(Any, True)),
        _protocol(voting_rounds=cast(Any, 2.0)),
        _protocol(executive_rounds=cast(Any, Number(4))),
        _protocol(max_messages_per_phase=-5),
    ):
        with pytest.raises(ValueError, match="^InvalidInput$"):
            new_game(5, group="B", protocol=bad_field, seed=1)

    with pytest.raises(ValueError, match="^InvalidInput$"):
        new_game(5, group="B", protocol=_protocol() | {"extra": 1}, seed=1)


def test_group_b_nomination_window_and_public_id_parity() -> None:
    opening = {
        "roles": ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"],
        "deck": ["Liberal"] * 6 + ["Fascist"] * 11,
        "president": 1,
    }
    g = new_game(
        5,
        group="B",
        rules=1,
        seed=7,
        opening=opening,
        protocol=_protocol(nomination_rounds=2),
    )
    assert g.legal_actions(1) == [
        {"ChooseDirection": "Clockwise"},
        {"ChooseDirection": "CounterClockwise"},
    ]
    assert g.legal_actions(0) == []
    obs = g.step(1, {"ChooseDirection": "Clockwise"})
    assert obs["public"]["discussion"]["public_id"] == 1
    assert obs["history"][-1] == {
        "DirectionChosen": {"direction": "Clockwise", "president": 1, "election": 1}
    }

    _speak_round(g, [2, 3, 4, 0, 1], "Silence")
    assert "Wait" in g.legal_actions(1)
    g.step(1, "Wait")
    assert g.observe(1)["public"]["discussion"]["round"] == 2
    assert g.observe(1)["public"]["discussion"]["direction"] == "Clockwise"

    _speak_round(g, [2, 3, 4, 0, 1], "Refuse")
    assert "Wait" not in g.legal_actions(1)
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(1, "Wait")

    # Nominate -> secret votes never advance public_id
    g.step(1, {"Nominate": 2})
    id_after_nom = g.observe(0)["public"]["discussion"]["public_id"]
    assert id_after_nom == 12  # 1 dir + 10 spoken + 1 nominated
    for seat in (0, 1, 2, 3):
        g.step(seat, {"Vote": "Yes"})
        assert g.observe(0)["public"]["discussion"]["public_id"] == id_after_nom
    g.step(4, {"Vote": "Yes"})
    disc = g.observe(0)["public"]["discussion"]
    assert disc["public_id"] == id_after_nom + 1
    assert disc["legislation_id"] == 1
    assert disc["election"] == 1

    # Private discard does not advance public_id; enactment advances public_id & election
    id_before_discard = disc["public_id"]
    g.step(1, {"Discard": "Liberal"})
    assert g.observe(0)["public"]["discussion"]["public_id"] == id_before_discard
    g.step(2, {"Discard": "Liberal"})
    disc_next = g.observe(0)["public"]["discussion"]
    assert disc_next["public_id"] == id_before_discard + 1
    assert disc_next["election"] == 2
    assert disc_next["subphase"] == "ChooseDirection"
    assert disc_next["round"] == 1

    # Group B record() rejects instead of emitting a corrupt Group A version: 1 record
    with pytest.raises(ValueError, match="group B replay not supported"):
        g.record()
