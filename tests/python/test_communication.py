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
                opts = obs["speech_options"]
                assert opts["silence"] is True
                assert opts["refuse"] is True
                assert opts["in_claim_window"] is False
                assert opts["deck_estimate_range"] == [0, 6]
                assert opts["trust_range"] == [-100, 100]
                assert opts["referenceable_public_id_max"] == prev_id
                expected_reply = [
                    ev["Spoken"]["public_id"]
                    for ev in obs["history"]
                    if isinstance(ev, dict) and "Spoken" in ev
                ]
                expected_own = [
                    ev["Spoken"]["public_id"]
                    for ev in obs["history"]
                    if isinstance(ev, dict)
                    and "Spoken" in ev
                    and ev["Spoken"]["seat"] == seat
                ]
                assert opts["reply_to_ids"] == expected_reply
                assert opts["supersedes_ids"] == expected_own
            else:
                assert obs.get("speech_options") is None
                with pytest.raises(ValueError, match="^IllegalAction$"):
                    game.step(other, {"Speak": speech})
        # Reject future unpublished references
        with pytest.raises(ValueError, match="^IllegalAction$"):
            game.step(
                seat,
                {"Speak": {"body": body, "reply_to": prev_id + 1, "supersedes": None}},
            )
        with pytest.raises(ValueError, match="^IllegalAction$"):
            game.step(
                seat,
                {"Speak": {"body": body, "reply_to": None, "supersedes": prev_id + 1}},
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

    # Nominate -> voting window ChooseDirection + Speak -> secret votes never advance public_id
    g.step(1, {"Nominate": 2})
    id_after_nom = g.observe(0)["public"]["discussion"]["public_id"]
    assert id_after_nom == 12  # 1 dir + 10 spoken + 1 nominated
    g.step(1, {"ChooseDirection": "Clockwise"})
    _speak_round(g, [2, 3, 4, 0, 1], "Silence")
    id_before_vote = g.observe(0)["public"]["discussion"]["public_id"]
    assert id_before_vote == 18  # 12 + 1 dir + 5 spoken
    for seat in (0, 1, 2, 3):
        g.step(seat, {"Vote": "Yes"})
        assert g.observe(0)["public"]["discussion"]["public_id"] == id_before_vote
    g.step(4, {"Vote": "Yes"})
    disc = g.observe(0)["public"]["discussion"]
    assert disc["public_id"] == id_before_vote + 1
    assert disc["legislation_id"] == 0
    assert disc["election"] == 1
    assert disc["direction"] == "Clockwise"
    assert disc["subphase"] == "Speak"
    assert disc["speaker"] == 3

    # Spectator discussion round reuses voting direction (Clockwise skipping 1, 2 -> 3, 4, 0)
    _speak_round(g, [3, 4, 0], "Silence")

    # Private discard does not advance public_id; enactment advances public_id & legislation_id
    id_before_discard = g.observe(0)["public"]["discussion"]["public_id"]
    g.step(1, {"Discard": "Liberal"})
    assert g.observe(0)["public"]["discussion"]["public_id"] == id_before_discard
    g.step(2, {"Discard": "Liberal"})
    disc_claim = g.observe(0)["public"]["discussion"]
    assert disc_claim["public_id"] == id_before_discard + 1
    assert disc_claim["election"] == 1
    assert disc_claim["legislation_id"] == 1
    assert disc_claim["subphase"] == "Claim"
    assert disc_claim["claim_role"] == "Chancellor"
    assert disc_claim["speaker"] == 2
    speech = {"body": "Silence", "reply_to": None, "supersedes": None}
    g.step(2, {"Speak": speech})
    disc_pres_claim = g.observe(0)["public"]["discussion"]
    assert disc_pres_claim["claim_role"] == "President"
    assert disc_pres_claim["speaker"] == 1
    g.step(1, {"Speak": speech})
    disc_next = g.observe(0)["public"]["discussion"]
    assert disc_next["public_id"] == id_before_discard + 3
    assert disc_next["election"] == 2
    assert disc_next["legislation_id"] == 1
    assert disc_next["subphase"] == "ChooseDirection"
    assert disc_next["round"] == 1

    # Group B record() rejects instead of emitting a corrupt Group A version: 1 record
    with pytest.raises(ValueError, match="group B replay not supported"):
        g.record()


def test_group_b_voting_window_rounds_and_zero_leakage() -> None:
    opening = {
        "roles": ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"],
        "deck": ["Liberal"] * 6 + ["Fascist"] * 11,
        "president": 0,
    }
    base = new_game(
        5,
        group="B",
        rules=1,
        seed=7,
        opening=opening,
        protocol=_protocol(nomination_rounds=1, voting_rounds=2),
    )
    base.step(0, {"ChooseDirection": "Clockwise"})
    _speak_round(base, [1, 2, 3, 4, 0], "Silence")
    base.step(0, {"Nominate": 1})

    disc = base.observe(0)["public"]["discussion"]
    assert disc["subphase"] == "ChooseDirection"
    assert disc["round"] == 1
    assert disc["max_rounds"] == 2
    assert disc["direction"] is None
    assert disc["speaker"] is None
    assert base.legal_actions(0) == [
        {"ChooseDirection": "Clockwise"},
        {"ChooseDirection": "CounterClockwise"},
    ]
    for other in (1, 2, 3, 4):
        assert base.legal_actions(other) == []

    base.step(0, {"ChooseDirection": "CounterClockwise"})
    _speak_round(base, [4, 3, 2, 1, 0], "Silence")
    id_before_votes = base.observe(0)["public"]["discussion"]["public_id"]
    assert base.observe(0)["public"]["discussion"]["speaker"] is None

    # Paired hidden-state test during ActOrWait: observer = Seat 3
    observer = 3
    g_none = base.fork()

    g_two = base.fork()
    g_two.step(2, {"Vote": "No"})
    g_two.step(0, "Wait")

    g_three = base.fork()
    g_three.step(0, {"Vote": "Yes"})
    g_three.step(1, {"Vote": "No"})
    g_three.step(2, "Wait")

    g_four = base.fork()
    g_four.step(0, {"Vote": "No"})
    g_four.step(1, {"Vote": "Yes"})
    g_four.step(2, {"Vote": "Yes"})
    g_four.step(4, {"Vote": "Yes"})

    ref_obs = g_none.observe(observer)
    ref_actions = g_none.legal_actions(observer)
    assert ref_actions == [{"Vote": "Yes"}, {"Vote": "No"}, "Wait"]
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g_none.fork().step(
            observer,
            {"Speak": {"body": "Silence", "reply_to": None, "supersedes": None}},
        )

    for variant in (g_two, g_three, g_four):
        obs = variant.observe(observer)
        assert obs == ref_obs
        assert obs["public"]["discussion"]["public_id"] == id_before_votes
        assert obs["public"]["discussion"] == ref_obs["public"]["discussion"]
        assert variant.legal_actions(observer) == ref_actions
        assert obs.get("speech_options") is None
        with pytest.raises(ValueError, match="^IllegalAction$"):
            variant.fork().step(
                observer,
                {"Speak": {"body": "Silence", "reply_to": None, "supersedes": None}},
            )

    # Round 2 Speak paired comparison: different already-voted sets & unrevealed ballots
    gx = base.fork()
    gx.step(0, {"Vote": "Yes"})
    for s in (1, 2, 3, 4):
        gx.step(s, "Wait")

    gy = base.fork()
    gy.step(0, {"Vote": "No"})
    gy.step(1, {"Vote": "Yes"})
    gy.step(2, {"Vote": "Yes"})
    gy.step(3, "Wait")
    gy.step(4, "Wait")

    assert gx.observe(0)["public"]["discussion"]["round"] == 2
    assert gx.observe(0)["public"]["discussion"]["direction"] == "CounterClockwise"

    voted_opts = None
    unvoted_opts = None
    for seat in (4, 3, 2, 1, 0):
        assert gx.observe(observer) == gy.observe(observer)
        assert gx.legal_actions(observer) == gy.legal_actions(observer)
        assert gx.observe(seat)["speech_options"] == gy.observe(seat)["speech_options"]
        if seat == 0:
            voted_opts = gx.observe(seat)["speech_options"]
        if seat == observer:
            unvoted_opts = gx.observe(seat)["speech_options"]
        speech = {"body": "Silence", "reply_to": None, "supersedes": None}
        gx.step(seat, {"Speak": speech})
        gy.step(seat, {"Speak": speech})
    assert voted_opts is not None
    assert unvoted_opts is not None
    for field in (
        "silence",
        "refuse",
        "in_claim_window",
        "enabled_categories",
        "claimable_legislations",
        "claimable_powers",
        "deck_estimate_range",
        "trust_range",
        "living_targets",
        "all_targets",
    ):
        assert voted_opts[field] == unvoted_opts[field]

    # Final round removes Wait; already-voted player rejected with IllegalAction & zero side effects
    obs_x_before = gx.observe(observer)
    obs_y_before = gy.observe(observer)
    assert obs_x_before == obs_y_before
    assert gx.legal_actions(0) == []
    assert gx.legal_actions(observer) == [{"Vote": "Yes"}, {"Vote": "No"}]
    with pytest.raises(ValueError, match="^IllegalAction$"):
        gx.step(0, {"Vote": "No"})
    with pytest.raises(ValueError, match="^IllegalAction$"):
        gy.step(0, {"Vote": "Yes"})
    with pytest.raises(ValueError, match="^IllegalAction$"):
        gx.step(observer, "Wait")
    assert gx.observe(observer) == obs_x_before
    assert gy.observe(observer) == obs_y_before

    # Complete remaining votes -> simultaneous reveal sorted by Seat, preserving direction/election
    id_before_reveal = gx.observe(0)["public"]["discussion"]["public_id"]
    assert id_before_reveal == id_before_votes + 5
    for s in (4, 3, 2, 1):
        gx.step(s, {"Vote": "Yes"})
    disc_after = gx.observe(0)["public"]["discussion"]
    assert gx.observe(0)["public"]["phase"] == "PresidentDiscard"
    assert disc_after["public_id"] == id_before_reveal + 1
    assert disc_after["election"] == 1
    assert disc_after["legislation_id"] == 0
    assert disc_after["direction"] == "CounterClockwise"
    assert disc_after["subphase"] == "Speak"
    assert disc_after["speaker"] == 4
    assert gx.observe(0)["history"][-2] == {
        "Revealed": {
            "votes": [[0, "Yes"], [1, "Yes"], [2, "Yes"], [3, "Yes"], [4, "Yes"]],
            "elected": True,
        }
    }


def _elect_yes(game: Any, president: int, chancellor: int, direction: str) -> None:
    n = game.observe(0)["public"]["players"]
    step_dir = 1 if direction == "Clockwise" else -1
    executed = set(game.observe(0)["public"].get("executed", []))
    order = [
        (president + step_dir * off) % n
        for off in range(1, n + 1)
        if (president + step_dir * off) % n not in executed
    ]
    game.step(president, {"ChooseDirection": direction})
    _speak_round(game, order, "Silence")
    game.step(president, {"Nominate": chancellor})
    game.step(president, {"ChooseDirection": direction})
    _speak_round(game, order, "Silence")
    for s in order:
        game.step(s, {"Vote": "Yes"})


def test_group_b_legislation_spectator_claim_executive_and_peek() -> None:
    opening = {
        "roles": [
            "Hitler",
            "Fascist",
            "Fascist",
            "Liberal",
            "Liberal",
            "Liberal",
            "Liberal",
        ],
        "deck": ["Fascist", "Fascist", "Liberal"] * 5 + ["Fascist", "Liberal"],
        "president": 0,
    }
    g = new_game(
        7,
        group="B",
        rules=1,
        seed=7,
        opening=opening,
        protocol=_protocol(
            nomination_rounds=1,
            voting_rounds=1,
            executive_rounds=2,
            legislation_spectator_rounds=1,
        ),
    )

    # Round 1: elect (0, 1) CounterClockwise -> spectators [6, 5, 4, 3, 2]
    _elect_yes(g, 0, 1, "CounterClockwise")
    disc = g.observe(0)["public"]["discussion"]
    assert disc["subphase"] == "Speak"
    assert disc["direction"] == "CounterClockwise"
    assert disc["speaker"] == 6
    assert g.legal_actions(0) == []
    assert g.legal_actions(1) == []
    _speak_round(g, [6, 5, 4, 3, 2], "Silence")
    g.step(0, {"Discard": "Liberal"})
    g.step(1, {"Discard": "Fascist"})

    # Ordered claiming: Chancellor (1) -> President (0)
    disc = g.observe(0)["public"]["discussion"]
    assert disc["subphase"] == "Claim"
    assert disc["claim_role"] == "Chancellor"
    assert disc["speaker"] == 1
    assert disc["legislation_id"] == 1
    for seat in range(7):
        assert g.legal_actions(seat) == []
        assert g.observe(seat)["hand"] == []
    refuse = {"body": "Refuse", "reply_to": None, "supersedes": None}
    silence = {"body": "Silence", "reply_to": None, "supersedes": None}
    g.step(1, {"Speak": refuse})
    disc = g.observe(0)["public"]["discussion"]
    assert disc["claim_role"] == "President"
    assert disc["speaker"] == 0
    assert g.observe(0)["history"][-1]["Spoken"]["speech"] == refuse
    g.step(0, {"Speak": silence})

    # Round 2: enact 2F -> triggers Investigate window (ChooseDirection -> Speak -> ActOrWait)
    _elect_yes(g, 1, 2, "Clockwise")
    _speak_round(g, [3, 4, 5, 6, 0], "Silence")
    g.step(1, {"Discard": "Liberal"})
    g.step(2, {"Discard": "Fascist"})
    g.step(2, {"Speak": silence})
    g.step(1, {"Speak": silence})
    assert g.observe(1)["public"]["phase"] == {"Executive": "Investigate"}
    assert g.legal_actions(1) == [
        {"ChooseDirection": "Clockwise"},
        {"ChooseDirection": "CounterClockwise"},
    ]
    g.step(1, {"ChooseDirection": "CounterClockwise"})
    inv_order = [0, 6, 5, 4, 3, 2, 1]
    _speak_round(g, inv_order, "Silence")
    assert "Wait" in g.legal_actions(1)
    g.step(1, "Wait")
    _speak_round(g, inv_order, "Refuse")
    assert "Wait" not in g.legal_actions(1)
    g.step(1, {"Investigate": 3})
    assert g.observe(1)["public"]["phase"] == "Nomination"

    # Zero spectator rounds ablation skips directly to PresidentDiscard
    g_zero = new_game(
        5,
        group="B",
        rules=1,
        seed=7,
        opening={
            "roles": ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"],
            "deck": ["Fascist", "Fascist", "Liberal"] * 5 + ["Fascist", "Liberal"],
            "president": 0,
        },
        protocol=_protocol(
            nomination_rounds=1,
            voting_rounds=1,
            executive_rounds=1,
            legislation_spectator_rounds=0,
        ),
    )
    for r in range(3):
        p = g_zero.observe(0)["public"]["president"]
        c = (p + 1) % 5
        _elect_yes(g_zero, p, c, "Clockwise")
        assert g_zero.observe(p)["public"]["discussion"]["subphase"] == "ActOrWait"
        g_zero.step(p, {"Discard": "Liberal"})
        g_zero.step(c, {"Discard": "Fascist"})
        g_zero.step(c, {"Speak": silence})
        g_zero.step(p, {"Speak": silence})
    # 5p 3F Peek bypasses ChooseDirection and Speak
    p_peek = g_zero.observe(0)["public"]["president"]
    assert g_zero.observe(p_peek)["public"]["phase"] == {"Executive": "Peek"}
    assert g_zero.legal_actions(p_peek) == ["Peek"]
    g_zero.step(p_peek, "Peek")
    assert g_zero.observe(p_peek)["public"]["phase"] == "Nomination"


@pytest.mark.parametrize("players", [5, 6, 7, 8, 9, 10])
def test_group_b_end_to_end_all_table_sizes(players: int) -> None:
    g = new_game(
        players,
        group="B",
        rules=1,
        seed=200 + players,
        protocol=_protocol(nomination_rounds=1, voting_rounds=2, executive_rounds=2),
    )
    speech = {"body": "Silence", "reply_to": None, "supersedes": None}
    steps = 0
    while g.observe(0)["public"]["phase"] != "Terminal":
        steps += 1
        assert steps < 5000
        disc = g.observe(0)["public"]["discussion"]
        speaker = disc["speaker"]
        if speaker is not None:
            assert g.observe(speaker)["speech_options"] is not None
            g.step(speaker, {"Speak": speech})
            continue
        progressed = False
        for seat in range(players):
            actions = g.legal_actions(seat)
            if not actions:
                continue
            action = next(
                (a for a in actions if a not in ("Wait", "RequestVeto")),
                actions[0],
            )
            g.step(seat, action)
            progressed = True
            break
        assert progressed
    disc_end = g.observe(0)["public"]["discussion"]
    assert disc_end["speaker"] is None
    assert disc_end["claim_role"] is None
    for seat in range(players):
        assert g.legal_actions(seat) == []
        assert g.observe(seat).get("speech_options") is None
        with pytest.raises(ValueError, match="^IllegalAction$"):
            g.step(seat, {"Speak": speech})


def _speech(body: Any) -> dict[str, Any]:
    return {"Speak": {"body": body, "reply_to": None, "supersedes": None}}


def _public_event_id(game: Any, predicate: Any) -> int:
    private_keys = {"Voted", "Hand", "Discarded", "PartyRevealed", "Peeked"}
    public_events = [
        ev
        for ev in game.observe(0)["history"]
        if not (isinstance(ev, dict) and next(iter(ev)) in private_keys)
    ]
    for idx, ev in enumerate(public_events):
        if predicate(ev):
            return idx + 1
    raise AssertionError("matching public event not found")


def _enact_with_discards(
    game: Any, president: int, chancellor: int, p_discard: str, c_discard: str
) -> None:
    _elect_yes(game, president, chancellor, "Clockwise")
    n = game.observe(0)["public"]["players"]
    executed = set(game.observe(0)["public"].get("executed", []))
    specs = [
        (president + off) % n
        for off in range(1, n + 1)
        if (president + off) % n not in executed
        and (president + off) % n not in (president, chancellor)
    ]
    _speak_round(game, specs, "Silence")
    game.step(president, {"Discard": p_discard})
    game.step(chancellor, {"Discard": c_discard})


def test_group_b_factual_claims_validation_and_lies() -> None:
    fas_deck = ["Fascist", "Fascist", "Liberal"] * 5 + ["Fascist", "Liberal"]
    roles7 = [
        "Hitler",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Liberal",
        "Liberal",
    ]
    g = new_game(
        7,
        group="B",
        rules=1,
        seed=7,
        opening={"roles": roles7, "deck": fas_deck, "president": 0},
        protocol=_protocol(nomination_rounds=1, voting_rounds=1, executive_rounds=1),
    )

    # Enact leg 1: (0, 1) discards L, F -> F
    _enact_with_discards(g, 0, 1, "Liberal", "Fascist")
    c_opts = g.observe(1)["speech_options"]
    assert c_opts["in_claim_window"] is True
    assert c_opts["enabled_categories"] == ["PolicyClaim"]
    assert c_opts["claimable_legislations"] == [
        {"legislation_id": 1, "election": 1, "role": "Chancellor", "max_liberals": 2}
    ]
    assert c_opts["claimable_powers"] == []
    assert c_opts["deck_estimate_range"] == [0, 6]

    snap_before = g.observe(1)
    # Unauthorized role, wrong leg id, out-of-range liberals, non-policy bodies
    for bad_body in (
        {"PolicyClaim": {"legislation_id": 1, "role": "President", "liberals": 1}},
        {"PolicyClaim": {"legislation_id": 0, "role": "Chancellor", "liberals": 1}},
        {"PolicyClaim": {"legislation_id": 1, "role": "Chancellor", "liberals": 3}},
        {"IdentityClaim": {"target": 0, "claim": "Liberal"}},
        {"DeckEstimate": {"liberal_remaining": 3}},
    ):
        with pytest.raises(ValueError, match="^IllegalAction$"):
            g.step(1, _speech(bad_body))
        assert g.observe(1) == snap_before

    with pytest.raises(ValueError, match="^InvalidInput$"):
        g.step(
            1,
            _speech(
                {
                    "PolicyClaim": {
                        "legislation_id": 1,
                        "role": "Chancellor",
                        "liberals": -1,
                    }
                }
            ),
        )
    assert g.observe(1) == snap_before

    # Chancellor can lie (claims 2L)
    g.step(
        1,
        _speech(
            {"PolicyClaim": {"legislation_id": 1, "role": "Chancellor", "liberals": 2}}
        ),
    )
    # President out-of-range 4 rejected, 3 allowed
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(
            0,
            _speech(
                {
                    "PolicyClaim": {
                        "legislation_id": 1,
                        "role": "President",
                        "liberals": 4,
                    }
                }
            ),
        )
    g.step(
        0,
        _speech(
            {"PolicyClaim": {"legislation_id": 1, "role": "President", "liberals": 3}}
        ),
    )

    # Enact leg 2 (1, 2) -> Investigate power
    _enact_with_discards(g, 1, 2, "Liberal", "Fascist")
    g.step(2, _speech("Silence"))
    g.step(1, _speech("Silence"))
    g.step(1, {"ChooseDirection": "Clockwise"})
    _speak_round(g, [2, 3, 4, 5, 6, 0, 1], "Silence")
    g.step(1, {"Investigate": 3})
    inv_pub_id = _public_event_id(g, lambda e: e == {"Investigated": 3})

    # Next nomination window: validate DeckEstimate, IdentityClaim, PowerClaim
    g.step(2, {"ChooseDirection": "Clockwise"})
    # Seat 3 has no office/power records
    s3_opts = g.observe(3)["speech_options"]
    assert s3_opts["in_claim_window"] is False
    assert s3_opts["claimable_legislations"] == []
    assert s3_opts["claimable_powers"] == []
    assert s3_opts["enabled_categories"] == [
        "IdentityClaim",
        "DeckEstimate",
        "Trust",
        "Challenge",
        "Stance",
        "Proposal",
        "Inquiry",
        "Retract",
    ]
    assert s3_opts["all_targets"] == list(range(7))
    assert s3_opts["living_targets"] == list(range(7))

    s3_before = g.observe(3)
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(3, _speech({"DeckEstimate": {"liberal_remaining": 7}}))
    with pytest.raises(ValueError, match="^InvalidInput$"):
        g.step(3, _speech({"DeckEstimate": {"liberal_remaining": -1}}))
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(3, _speech({"IdentityClaim": {"target": 7, "claim": "Liberal"}}))
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(
            3,
            _speech(
                {
                    "PowerClaim": {
                        "Investigate": {
                            "public_id": inv_pub_id,
                            "target": 3,
                            "party": "Liberal",
                        }
                    }
                }
            ),
        )
    assert g.observe(3) == s3_before

    g.step(3, _speech({"DeckEstimate": {"liberal_remaining": 0}}))
    g.step(4, _speech({"DeckEstimate": {"liberal_remaining": 6}}))
    g.step(5, _speech({"IdentityClaim": {"target": 5, "claim": "NotHitler"}}))
    g.step(6, _speech({"IdentityClaim": {"target": 0, "claim": "Hitler"}}))
    g.step(0, _speech({"IdentityClaim": {"target": 1, "claim": "Fascist"}}))

    # Seat 1 can lie about Investigate (Seat 3 is Liberal, claims Fascist)
    s1_opts = g.observe(1)["speech_options"]
    assert s1_opts["enabled_categories"] == [
        "PolicyClaim",
        "PowerClaim",
        "IdentityClaim",
        "DeckEstimate",
        "Trust",
        "Challenge",
        "Stance",
        "Proposal",
        "Inquiry",
        "Retract",
    ]
    assert s1_opts["claimable_powers"] == [
        {"Investigate": {"public_id": inv_pub_id, "election": 2, "target": 3}}
    ]
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(
            1,
            _speech(
                {
                    "PowerClaim": {
                        "Investigate": {
                            "public_id": inv_pub_id,
                            "target": 4,
                            "party": "Liberal",
                        }
                    }
                }
            ),
        )
    g.step(
        1,
        _speech(
            {
                "PowerClaim": {
                    "Investigate": {
                        "public_id": inv_pub_id,
                        "target": 3,
                        "party": "Fascist",
                    }
                }
            }
        ),
    )

    # 5p Peek power claim with ordered cards
    roles5 = ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"]
    g5 = new_game(
        5,
        group="B",
        rules=1,
        seed=7,
        opening={"roles": roles5, "deck": fas_deck, "president": 0},
        protocol=_protocol(nomination_rounds=1, voting_rounds=1, executive_rounds=1),
    )
    for r in range(3):
        p = r
        c = (r + 1) % 5
        _enact_with_discards(g5, p, c, "Liberal", "Fascist")
        g5.step(c, _speech("Silence"))
        g5.step(p, _speech("Silence"))
    peek_pub_id = g5.observe(2)["public"]["discussion"]["public_id"]
    g5.step(2, "Peek")
    g5.step(3, {"ChooseDirection": "Clockwise"})
    for s in (4, 0, 1):
        with pytest.raises(ValueError, match="^IllegalAction$"):
            g5.step(
                s,
                _speech(
                    {
                        "PowerClaim": {
                            "Peek": {
                                "public_id": peek_pub_id,
                                "cards": ["Liberal", "Liberal", "Liberal"],
                            }
                        }
                    }
                ),
            )
        g5.step(s, _speech("Silence"))
    assert g5.observe(2)["speech_options"]["claimable_powers"] == [
        {"Peek": {"public_id": peek_pub_id, "election": 3}}
    ]
    g5.step(
        2,
        _speech(
            {
                "PowerClaim": {
                    "Peek": {
                        "public_id": peek_pub_id,
                        "cards": ["Liberal", "Fascist", "Liberal"],
                    }
                }
            }
        ),
    )


def test_group_b_factual_claims_zero_leakage_and_ablations() -> None:
    proto = _protocol(nomination_rounds=1, voting_rounds=1, executive_rounds=1)
    roles5 = ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"]

    # 1. Paired policy hands ([L, L, F] vs [L, F, F], both enact L)
    deck_a = ["Liberal", "Liberal", "Fascist"] + ["Liberal"] * 4 + ["Fascist"] * 10
    deck_b = ["Liberal", "Fascist", "Fascist"] + ["Liberal"] * 5 + ["Fascist"] * 9
    ga = new_game(
        5,
        group="B",
        seed=7,
        opening={"roles": roles5, "deck": deck_a, "president": 0},
        protocol=proto,
    )
    gb = new_game(
        5,
        group="B",
        seed=7,
        opening={"roles": roles5, "deck": deck_b, "president": 0},
        protocol=proto,
    )
    _enact_with_discards(ga, 0, 1, "Fascist", "Liberal")
    _enact_with_discards(gb, 0, 1, "Fascist", "Fascist")
    for s in range(5):
        assert ga.observe(s)["public"] == gb.observe(s)["public"]
        assert ga.observe(s).get("speech_options") == gb.observe(s).get(
            "speech_options"
        )
        if s not in (0, 1):
            assert ga.observe(s)["history"] == gb.observe(s)["history"]
    for libs in (0, 1, 2):
        msg = _speech(
            {
                "PolicyClaim": {
                    "legislation_id": 1,
                    "role": "Chancellor",
                    "liberals": libs,
                }
            }
        )
        ga.fork().step(1, msg)
        gb.fork().step(1, msg)

    # 2. Paired investigated party (Seat 3 Liberal vs Fascist)
    fas_deck = ["Fascist", "Fascist", "Liberal"] * 5 + ["Fascist", "Liberal"]
    roles_l = [
        "Hitler",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Liberal",
        "Liberal",
    ]
    roles_f = [
        "Hitler",
        "Fascist",
        "Liberal",
        "Fascist",
        "Liberal",
        "Liberal",
        "Liberal",
    ]
    gi_l = new_game(
        7,
        group="B",
        seed=7,
        opening={"roles": roles_l, "deck": fas_deck, "president": 0},
        protocol=proto,
    )
    gi_f = new_game(
        7,
        group="B",
        seed=7,
        opening={"roles": roles_f, "deck": fas_deck, "president": 0},
        protocol=proto,
    )
    for g in (gi_l, gi_f):
        _enact_with_discards(g, 0, 1, "Liberal", "Fascist")
        g.step(1, _speech("Silence"))
        g.step(0, _speech("Silence"))
        _enact_with_discards(g, 1, 2, "Liberal", "Fascist")
        g.step(2, _speech("Silence"))
        g.step(1, _speech("Silence"))
        g.step(1, {"ChooseDirection": "Clockwise"})
        _speak_round(g, [2, 3, 4, 5, 6, 0, 1], "Silence")
        g.step(1, {"Investigate": 3})
        g.step(2, {"ChooseDirection": "Clockwise"})
        for s in (3, 4, 5, 6, 0):
            g.step(s, _speech("Silence"))
    for s in range(7):
        assert gi_l.observe(s)["public"] == gi_f.observe(s)["public"]
        assert gi_l.observe(s).get("speech_options") == gi_f.observe(s).get(
            "speech_options"
        )
        if s != 1:
            assert gi_l.observe(s)["history"] == gi_f.observe(s)["history"]

    # 3. Ablation toggles for each of the 4 factual categories
    for key in ("policy_claim", "power_claim", "identity_claim", "deck_estimate"):
        ablated = _protocol(
            nomination_rounds=1,
            voting_rounds=1,
            executive_rounds=1,
            **{key: False},
        )
        g = new_game(
            7,
            group="B",
            seed=7,
            opening={"roles": roles_l, "deck": fas_deck, "president": 0},
            protocol=ablated,
        )
        _enact_with_discards(g, 0, 1, "Liberal", "Fascist")
        if key == "policy_claim":
            assert g.observe(1)["speech_options"]["enabled_categories"] == []
            assert g.observe(1)["speech_options"]["claimable_legislations"] == []
            with pytest.raises(ValueError, match="^IllegalAction$"):
                g.step(
                    1,
                    _speech(
                        {
                            "PolicyClaim": {
                                "legislation_id": 1,
                                "role": "Chancellor",
                                "liberals": 1,
                            }
                        }
                    ),
                )
        g.step(1, _speech("Refuse"))
        g.step(0, _speech("Silence"))
        _enact_with_discards(g, 1, 2, "Liberal", "Fascist")
        g.step(2, _speech("Silence"))
        g.step(1, _speech("Silence"))
        g.step(1, {"ChooseDirection": "Clockwise"})
        _speak_round(g, [2, 3, 4, 5, 6, 0, 1], "Silence")
        g.step(1, {"Investigate": 3})
        inv_id = _public_event_id(g, lambda e: e == {"Investigated": 3})
        g.step(2, {"ChooseDirection": "Clockwise"})
        for s in (3, 4, 5, 6, 0):
            opts = g.observe(s)["speech_options"]
            if key == "identity_claim":
                assert "IdentityClaim" not in opts["enabled_categories"]
                with pytest.raises(ValueError, match="^IllegalAction$"):
                    g.step(
                        s, _speech({"IdentityClaim": {"target": 0, "claim": "Liberal"}})
                    )
            if key == "deck_estimate":
                assert "DeckEstimate" not in opts["enabled_categories"]
                with pytest.raises(ValueError, match="^IllegalAction$"):
                    g.step(s, _speech({"DeckEstimate": {"liberal_remaining": 3}}))
            g.step(s, _speech("Silence"))
        s1_opts = g.observe(1)["speech_options"]
        if key == "power_claim":
            assert "PowerClaim" not in s1_opts["enabled_categories"]
            assert s1_opts["claimable_powers"] == []
            with pytest.raises(ValueError, match="^IllegalAction$"):
                g.step(
                    1,
                    _speech(
                        {
                            "PowerClaim": {
                                "Investigate": {
                                    "public_id": inv_id,
                                    "target": 3,
                                    "party": "Liberal",
                                }
                            }
                        }
                    ),
                )
        assert s1_opts["silence"] is True
        assert s1_opts["refuse"] is True
        g.step(1, _speech("Refuse"))
        g.step(2, _speech("Silence"))


def test_group_b_relational_messages_envelopes_and_strict_inputs() -> None:
    class IntSub(int):
        pass

    opening = {
        "roles": ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"],
        "deck": ["Liberal"] * 6 + ["Fascist"] * 11,
        "president": 0,
    }
    g = new_game(
        5,
        group="B",
        rules=1,
        seed=7,
        opening=opening,
        protocol=_protocol(nomination_rounds=2, voting_rounds=1, executive_rounds=1),
    )
    g.step(0, {"ChooseDirection": "Clockwise"})
    opts = g.observe(1)["speech_options"]
    assert opts["trust_range"] == [-100, 100]
    assert opts["referenceable_public_id_max"] == 1
    assert opts["reply_to_ids"] == []
    assert opts["supersedes_ids"] == []

    snap = g.observe(1)
    # InvalidInput: float, bool, int subclass, i8 overflow, Peek in Proposal, free text, private channel, unknown fields
    for bad_input in (
        _speech({"Trust": {"target": 0, "score": 10.0}}),
        _speech({"Trust": {"target": 0, "score": True}}),
        _speech({"Trust": {"target": 0, "score": IntSub(5)}}),
        _speech({"Trust": {"target": 0, "score": 128}}),
        _speech({"Trust": {"target": 0, "score": -129}}),
        _speech({"Proposal": {"kind": "Commit", "target_action": "Peek"}}),
        _speech("hello free text"),
        {
            "Speak": {
                "body": "Silence",
                "reply_to": None,
                "supersedes": None,
                "channel": "private",
            }
        },
        {
            "Speak": {
                "body": "Silence",
                "reply_to": None,
                "supersedes": None,
                "extra": 1,
            }
        },
    ):
        with pytest.raises(ValueError, match="^InvalidInput$"):
            g.step(1, bad_input)
        assert g.observe(1) == snap

    # IllegalAction: out-of-range trust, VoteIntent outside Voting, invalid refs, non-speech Retract/reply_to/supersedes
    for bad_action in (
        _speech({"Trust": {"target": 0, "score": -101}}),
        _speech({"Trust": {"target": 0, "score": 101}}),
        _speech({"Stance": {"VoteIntent": {"ballot": "Yes"}}}),
        _speech(
            {
                "Proposal": {
                    "kind": "Commit",
                    "target_action": {
                        "Vote": {"president": 0, "chancellor": 0, "ballot": "Yes"}
                    },
                }
            }
        ),
        _speech(
            {
                "Challenge": {
                    "kind": "QuestionClaim",
                    "target": 0,
                    "reference": None,
                    "secondary_reference": None,
                }
            }
        ),
        _speech(
            {
                "Challenge": {
                    "kind": "Contradiction",
                    "target": 0,
                    "reference": 1,
                    "secondary_reference": 1,
                }
            }
        ),
        _speech({"Retract": {"target_public_id": 1}}),
        {"Speak": {"body": "Refuse", "reply_to": 1, "supersedes": None}},
        {"Speak": {"body": "Silence", "reply_to": None, "supersedes": 1}},
    ):
        with pytest.raises(ValueError, match="^IllegalAction$"):
            g.step(1, bad_action)
        assert g.observe(1) == snap

    # Valid Trust boundaries (-100, 0, 100), Proposal, Inquiry
    g.step(1, _speech({"Trust": {"target": 0, "score": -100}}))
    msg1_id = g.observe(0)["public"]["discussion"]["public_id"]
    assert msg1_id == 2
    g.step(2, _speech({"Trust": {"target": 0, "score": 0}}))
    g.step(3, _speech({"Trust": {"target": 0, "score": 100}}))
    g.step(
        4,
        _speech(
            {
                "Proposal": {
                    "kind": {"Suggest": {"to": 0}},
                    "target_action": {"Nominate": 2},
                }
            }
        ),
    )
    g.step(0, _speech({"Inquiry": {"target": 1, "topic": "Identity"}}))
    inq_id = g.observe(0)["public"]["discussion"]["public_id"]

    # Round 2: Seat 1 cannot retract another seat's msg, CAN reply-Refuse inquiry,
    # CAN QuestionClaim & Contradiction, and CAN retract own msg preserving history
    g.step(0, "Wait")
    s1_opts = g.observe(1)["speech_options"]
    assert s1_opts["supersedes_ids"] == [msg1_id]
    assert "Retract" in s1_opts["enabled_categories"]
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(1, _speech({"Retract": {"target_public_id": inq_id}}))
    with pytest.raises(ValueError, match="^IllegalAction$"):
        g.step(
            1,
            {"Speak": {"body": "Silence", "reply_to": None, "supersedes": inq_id}},
        )

    retract = {
        "body": {"Retract": {"target_public_id": msg1_id}},
        "reply_to": inq_id,
        "supersedes": msg1_id,
    }
    g.step(1, {"Speak": retract})
    hist = g.observe(0)["history"]
    assert any(
        isinstance(e, dict)
        and "Spoken" in e
        and e["Spoken"]["public_id"] == msg1_id
        and e["Spoken"]["speech"]["body"] == {"Trust": {"target": 0, "score": -100}}
        for e in hist
    )
    assert hist[-1]["Spoken"]["speech"] == retract

    # Enter Voting: VoteIntent allowed and does not constrain actual vote
    g.step(
        2,
        _speech(
            {
                "Challenge": {
                    "kind": "Contradiction",
                    "target": 1,
                    "reference": 1,
                    "secondary_reference": msg1_id,
                }
            }
        ),
    )
    g.step(
        3,
        _speech(
            {
                "Stance": {"Candidate": {"target": 2, "support": True}},
            }
        ),
    )
    g.step(
        4,
        _speech(
            {
                "Stance": {
                    "Government": {"president": 0, "chancellor": 1, "support": False}
                },
            }
        ),
    )
    g.step(
        0,
        {"Speak": {"body": "Refuse", "reply_to": inq_id, "supersedes": None}},
    )
    g.step(0, {"Nominate": 1})
    g.step(0, {"ChooseDirection": "Clockwise"})
    g.step(1, _speech({"Stance": {"VoteIntent": {"ballot": "No"}}}))
    _speak_round(g, [2, 3, 4, 0], "Silence")
    assert g.legal_actions(1) == [{"Vote": "Yes"}, {"Vote": "No"}]
    g.step(1, {"Vote": "Yes"})


def test_group_b_max_messages_per_phase_and_full_ten_category_ablation() -> None:
    opening = {
        "roles": ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"],
        "deck": ["Liberal"] * 6 + ["Fascist"] * 11,
        "president": 0,
    }
    # Cap of 1 substantive message per phase
    gc = new_game(
        5,
        group="B",
        seed=7,
        opening=opening,
        protocol=_protocol(
            nomination_rounds=2, voting_rounds=1, max_messages_per_phase=1
        ),
    )
    gc.step(0, {"ChooseDirection": "Clockwise"})
    gc.step(1, _speech("Silence"))
    gc.step(2, _speech("Refuse"))
    gc.step(3, _speech({"Trust": {"target": 0, "score": 10}}))
    opts = gc.observe(4)["speech_options"]
    assert opts["enabled_categories"] == []
    assert opts["silence"] is True
    assert opts["refuse"] is True
    snap = gc.observe(4)
    with pytest.raises(ValueError, match="^IllegalAction$"):
        gc.step(4, _speech({"DeckEstimate": {"liberal_remaining": 3}}))
    assert gc.observe(4) == snap
    gc.step(4, _speech("Refuse"))
    gc.step(0, _speech("Silence"))
    gc.step(0, "Wait")
    # Still capped in Round 2 of Nomination
    assert gc.observe(1)["speech_options"]["enabled_categories"] == []
    _speak_round(gc, [1, 2, 3, 4, 0], "Silence")
    gc.step(0, {"Nominate": 1})
    gc.step(0, {"ChooseDirection": "Clockwise"})
    # Reset in Voting
    assert "Trust" in gc.observe(1)["speech_options"]["enabled_categories"]

    # Disable all 10 categories individually + all 10 simultaneously
    all_keys = (
        "policy_claim",
        "power_claim",
        "identity_claim",
        "trust",
        "challenge",
        "deck_estimate",
        "stance",
        "proposal",
        "inquiry",
        "retract",
    )
    key_to_cat = {
        "policy_claim": "PolicyClaim",
        "power_claim": "PowerClaim",
        "identity_claim": "IdentityClaim",
        "trust": "Trust",
        "challenge": "Challenge",
        "deck_estimate": "DeckEstimate",
        "stance": "Stance",
        "proposal": "Proposal",
        "inquiry": "Inquiry",
        "retract": "Retract",
    }
    cases: list[dict[str, bool]] = [{k: False} for k in all_keys] + [
        {k: False for k in all_keys}
    ]
    for overrides in cases:
        ga = new_game(
            5,
            group="B",
            seed=7,
            opening=opening,
            protocol=_protocol(nomination_rounds=1, voting_rounds=1, **overrides),
        )
        ga.step(0, {"ChooseDirection": "Clockwise"})
        s1_opts = ga.observe(1)["speech_options"]
        assert s1_opts["silence"] is True
        assert s1_opts["refuse"] is True
        for k in overrides:
            assert key_to_cat[k] not in s1_opts["enabled_categories"]
        if len(overrides) == 10:
            assert s1_opts["enabled_categories"] == []
            with pytest.raises(ValueError, match="^IllegalAction$"):
                ga.step(1, _speech({"Trust": {"target": 0, "score": 0}}))
        ga.step(1, _speech("Refuse"))
        _speak_round(ga, [2, 3, 4, 0], "Silence")
        ga.step(0, {"Nominate": 1})
