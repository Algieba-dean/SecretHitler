from pathlib import Path
from typing import Any

import pytest
import research


def _full_fields(base: float) -> dict[str, Any]:
    return {
        "identity_probs": {
            "0": {"Liberal": 1.0 - base, "Fascist": base, "Hitler": 0.0},
            "1": {"Liberal": 0.5, "Fascist": 0.25, "Hitler": 0.25},
        },
        "claim_credibility": 0.0,
        "deck_estimate": {"liberal_remaining": 4.0},
        "government_eval": base,
        "action_win_rates": {"Wait": 0.5, "Nominate:1": 0.0},
    }


def _na_fields() -> dict[str, Any]:
    return {
        "identity_probs": research.NOT_APPLICABLE,
        "claim_credibility": research.not_applicable("no_active_claim"),
        "deck_estimate": 0.0,
        "government_eval": research.not_applicable("no_government_nominated"),
        "action_win_rates": {"Wait": 0.0},
    }


def test_sequential_message_logs_before_and_after_per_seat_and_roundtrips_jsonl(
    tmp_path: Path,
) -> None:
    logger = research.JudgmentLogger()
    created = logger.log_sequential_message(
        position=2,
        public_id=1,
        election=1,
        event_kind="Spoken",
        provider_before=lambda seat: _na_fields() if seat == 0 else _full_fields(0.2),
        provider_after=lambda seat: _full_fields(0.3 if seat == 0 else 0.4),
        seats=[0, 1, 2],
    )

    assert len(created) == 6
    assert [r.timing for r in created] == [
        "before",
        "before",
        "before",
        "after",
        "after",
        "after",
    ]
    assert all(r.event_scope == "message" for r in created)
    assert all(r.batch_size is None for r in created)
    assert all((r.position, r.public_id, r.election) == (2, 1, 1) for r in created)

    out_path = tmp_path / "judgments.jsonl"
    logger.write_jsonl(out_path)
    loaded = research.read_judgments_jsonl(out_path)
    assert loaded == list(logger.records)

    # Explicit not_applicable markers remain distinct from legitimate 0.0 values
    seat0_before = next(r for r in loaded if r.seat == 0 and r.timing == "before")
    assert research.is_not_applicable(seat0_before.identity_probs)
    assert seat0_before.claim_credibility == {
        "status": "not_applicable",
        "reason": "no_active_claim",
    }
    assert seat0_before.deck_estimate == 0.0
    assert not research.is_not_applicable(seat0_before.deck_estimate)
    assert seat0_before.action_win_rates == {"Wait": 0.0}

    seat0_after = next(r for r in loaded if r.seat == 0 and r.timing == "after")
    assert seat0_after.claim_credibility == 0.0
    assert not research.is_not_applicable(seat0_after.claim_credibility)
    assert not research.is_not_applicable(seat0_after.identity_probs)
    assert seat0_after.identity_probs == {
        "0": {"Liberal": 0.7, "Fascist": 0.3, "Hitler": 0.0},
        "1": {"Liberal": 0.5, "Fascist": 0.25, "Hitler": 0.25},
    }


def test_rejects_raw_none_bool_nan_and_duplicate_keys() -> None:
    logger = research.JudgmentLogger()

    bad_none = _full_fields(0.5)
    bad_none["claim_credibility"] = None
    with pytest.raises(ValueError, match="claim_credibility"):
        logger.log_sequential_message(
            position=1,
            public_id=1,
            election=1,
            event_kind="Spoken",
            provider_before=lambda _seat: bad_none,
            provider_after=lambda _seat: _full_fields(0.5),
            seats=[0],
        )

    bad_bool = _full_fields(0.5)
    bad_bool["government_eval"] = False
    with pytest.raises(ValueError, match="government_eval"):
        logger.log_sequential_message(
            position=1,
            public_id=1,
            election=1,
            event_kind="Spoken",
            provider_before=lambda _seat: bad_bool,
            provider_after=lambda _seat: _full_fields(0.5),
            seats=[0],
        )

    bad_nan = _full_fields(0.5)
    bad_nan["deck_estimate"] = float("nan")
    with pytest.raises(ValueError, match="deck_estimate"):
        logger.log_sequential_message(
            position=1,
            public_id=1,
            election=1,
            event_kind="Spoken",
            provider_before=lambda _seat: bad_nan,
            provider_after=lambda _seat: _full_fields(0.5),
            seats=[0],
        )

    # First valid call succeeds; repeating the same key fails
    logger.log_sequential_message(
        position=1,
        public_id=1,
        election=1,
        event_kind="Spoken",
        provider_before=lambda _seat: _full_fields(0.5),
        provider_after=lambda _seat: _full_fields(0.6),
        seats=[0],
    )
    with pytest.raises(ValueError, match="duplicate"):
        logger.log_sequential_message(
            position=1,
            public_id=1,
            election=1,
            event_kind="Spoken",
            provider_before=lambda _seat: _full_fields(0.5),
            provider_after=lambda _seat: _full_fields(0.6),
            seats=[0],
        )


def test_simultaneous_batch_logs_single_before_and_after_group_without_intra_batch_order() -> (
    None
):
    logger = research.JudgmentLogger()
    created = logger.log_simultaneous_batch(
        position=15,
        public_id=12,
        election=1,
        event_kind="Revealed",
        batch_size=5,
        provider_before=lambda _seat: _na_fields(),
        provider_after=lambda seat: _full_fields(0.1 * (seat + 1)),
        seats=[0, 1, 2, 3, 4],
    )

    # Exactly 1 before group (5 seats) + 1 after group (5 seats) for the entire batch
    assert len(created) == 10
    before = [r for r in created if r.timing == "before"]
    after = [r for r in created if r.timing == "after"]
    assert [r.seat for r in before] == [0, 1, 2, 3, 4]
    assert [r.seat for r in after] == [0, 1, 2, 3, 4]
    assert all(r.event_scope == "batch" for r in created)
    assert all(r.batch_size == 5 for r in created)
    assert all(r.event_kind == "Revealed" for r in created)

    for bad_size in (0, -1, True):
        with pytest.raises(ValueError, match="batch_size"):
            logger.log_simultaneous_batch(
                position=16,
                public_id=13,
                election=1,
                event_kind="Revealed",
                batch_size=bad_size,
                provider_before=lambda _seat: _na_fields(),
                provider_after=lambda _seat: _full_fields(0.5),
                seats=[0],
            )

    # JSONL parser forbids fabricated intra-batch ordering metadata
    import json

    raw_line = logger.to_jsonl().splitlines()[0]
    for forbidden_key in (
        "batch_index",
        "item_index",
        "intra_batch_order",
        "ballot_order",
        "reveal_order",
    ):
        tampered = json.loads(raw_line)
        tampered[forbidden_key] = 0
        with pytest.raises(ValueError, match="intra-batch"):
            research.parse_judgments_jsonl(json.dumps(tampered))


def test_to_flat_rows_produces_scalar_parquet_ready_rows_preserving_na_vs_zero() -> (
    None
):
    import json

    logger = research.JudgmentLogger()
    logger.log_sequential_message(
        position=4,
        public_id=3,
        election=1,
        event_kind="Spoken",
        provider_before=lambda _seat: _na_fields(),
        provider_after=lambda _seat: _full_fields(0.25),
        seats=[0],
    )
    logger.log_simultaneous_batch(
        position=10,
        public_id=8,
        election=1,
        event_kind="Revealed",
        batch_size=5,
        provider_before=lambda _seat: _na_fields(),
        provider_after=lambda _seat: _full_fields(0.5),
        seats=[0],
    )

    rows = research.to_flat_rows(logger.records)
    assert rows == logger.to_flat_rows()
    assert len(rows) == 4

    # Uniform columns and strictly scalar values across every row
    expected_keys = set(rows[0].keys())
    for row in rows:
        assert set(row.keys()) == expected_keys
        for val in row.values():
            assert val is None or isinstance(val, (str, int, float, bool))

    before_row = rows[0]
    assert before_row["event_scope"] == "message"
    assert before_row["batch_size"] is None
    assert before_row["identity_probs_status"] == "not_applicable"
    assert before_row["identity_probs_na_reason"] == "not_applicable"
    assert before_row["identity_probs_value"] is None
    assert before_row["identity_probs_json"] is None
    assert before_row["claim_credibility_status"] == "not_applicable"
    assert before_row["claim_credibility_na_reason"] == "no_active_claim"
    assert before_row["deck_estimate_status"] == "present"
    assert before_row["deck_estimate_na_reason"] is None
    assert before_row["deck_estimate_value"] == 0.0
    assert before_row["action_win_rates_status"] == "present"
    assert before_row["action_win_rates_value"] is None
    assert json.loads(str(before_row["action_win_rates_json"])) == {"Wait": 0.0}

    after_row = rows[1]
    assert after_row["claim_credibility_status"] == "present"
    assert after_row["claim_credibility_na_reason"] is None
    assert after_row["claim_credibility_value"] == 0.0

    batch_row = rows[3]
    assert batch_row["event_scope"] == "batch"
    assert batch_row["batch_size"] == 5


def _build_group_b_record_and_judgments() -> tuple[str, list[research.JudgmentRecord]]:
    import game_python

    protocol: dict[str, Any] = {
        "version": 1,
        "nomination_rounds": 1,
        "voting_rounds": 1,
        "executive_rounds": 1,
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
    opening = {
        "president": 4,
        "roles": ["Hitler", "Fascist", "Liberal", "Liberal", "Liberal"],
        "deck": ["Liberal", "Fascist", "Fascist"] * 5 + ["Liberal", "Fascist"],
    }
    game = game_python.new_game(
        5, group="B", opening=opening, seed=42, protocol=protocol
    )
    logger = research.JudgmentLogger()

    def step_and_log(seat: int, action: Any, event_kind: str | None = None) -> None:
        obs_before = game.observe(seat)
        pub_before = obs_before["public"]["discussion"]["public_id"]
        game.step(seat, action)
        pos = game.position()
        obs_after = game.observe(seat)
        disc_after = obs_after["public"]["discussion"]
        pub_after = disc_after["public_id"]
        election = disc_after["election"]
        if event_kind == "Spoken":
            assert pub_after == pub_before + 1
            logger.log_sequential_message(
                position=pos,
                public_id=pub_after,
                election=election,
                event_kind="Spoken",
                provider_before=lambda s: _full_fields(0.1 * (s + 1)),
                provider_after=lambda s: _full_fields(0.15 * (s + 1)),
                seats=[0, 1, 2, 3, 4],
            )
        elif event_kind == "Revealed":
            logger.log_simultaneous_batch(
                position=pos,
                public_id=pub_after,
                election=election,
                event_kind="Revealed",
                batch_size=5,
                provider_before=lambda _s: _na_fields(),
                provider_after=lambda s: _full_fields(0.05 * (s + 1)),
                seats=[0, 1, 2, 3, 4],
            )

    def silence() -> dict[str, Any]:
        return {"Speak": {"body": "Silence", "reply_to": None, "supersedes": None}}

    step_and_log(4, {"ChooseDirection": "Clockwise"})
    for speaker in [0, 1, 2, 3, 4]:
        step_and_log(speaker, silence(), event_kind="Spoken")
    step_and_log(4, {"Nominate": 1})
    step_and_log(4, {"ChooseDirection": "Clockwise"})
    for speaker in [0, 1, 2, 3, 4]:
        step_and_log(speaker, silence(), event_kind="Spoken")
    for voter in [0, 1, 2, 3]:
        step_and_log(voter, {"Vote": "Yes"})
    step_and_log(4, {"Vote": "Yes"}, event_kind="Revealed")

    return game.record(), list(logger.records)


def test_player_view_rewind_isolates_future_events_and_other_seats() -> None:
    import game_python

    record_text, judgments = _build_group_b_record_and_judgments()
    replay = game_python.load_record(record_text)

    # Simulate omniscient inspection of end-of-game state and all seats' judgments
    end_game = replay.at(replay.position())
    assert end_game.observe(0)["public"]["phase"] == "PresidentDiscard"
    assert len({j.seat for j in judgments}) == 5
    assert max(j.position for j in judgments) == replay.position()

    # Rewind to position 3 (after 2 spoken messages, before nomination & vote reveal)
    target_pos = 3
    target_seat = 2
    expected_obs = replay.at(target_pos).observe(target_seat)
    expected_pub_id = expected_obs["public"]["discussion"]["public_id"]

    view = research.player_view_at(
        record_text,
        judgments,
        position=target_pos,
        seat=target_seat,
    )
    assert view.position == target_pos
    assert view.seat == target_seat
    assert view.public_id == expected_pub_id
    assert view.election == expected_obs["public"]["discussion"]["election"]
    assert view.observation == expected_obs
    assert view.own_judgments
    assert all(j.seat == target_seat for j in view.own_judgments)
    assert all(j.position <= target_pos for j in view.own_judgments)
    assert all(
        j.public_id is not None and j.public_id <= expected_pub_id
        for j in view.own_judgments
    )

    # Requesting another seat's private judgments raises IsolationViolation
    with pytest.raises(research.IsolationViolation, match="other seat"):
        research.player_view_at(
            record_text,
            judgments,
            position=target_pos,
            seat=target_seat,
            requested_judgment_seat=0,
        )


def test_verify_judgment_isolation_passes_clean_group_b_and_group_a() -> None:
    import game_python

    record_b, judgments_b = _build_group_b_record_and_judgments()
    report_b = research.verify_judgment_isolation(record_b, judgments_b)
    assert report_b.ok is True
    assert report_b.checked_seats == 5
    assert (
        report_b.checked_positions == game_python.load_record(record_b).position() + 1
    )
    assert report_b.judgment_count == len(judgments_b)

    # Group A v1 record with no discussion/public_id works cleanly too
    game_a = game_python.new_game(5, group="A", seed=7)
    president = game_a.observe(0)["public"]["president"]
    game_a.step(president, {"Nominate": (president + 1) % 5})
    logger_a = research.JudgmentLogger()
    logger_a.log_sequential_message(
        position=1,
        public_id=None,
        election=None,
        event_kind="Nominated",
        provider_before=lambda _s: _na_fields(),
        provider_after=lambda _s: _full_fields(0.5),
        seats=[0, 1, 2, 3, 4],
    )
    report_a = research.verify_judgment_isolation(
        game_a.record(), list(logger_a.records)
    )
    assert report_a.ok is True
    assert report_a.checked_positions == 2
    assert report_a.checked_seats == 5


def test_verify_judgment_isolation_allows_group_b_periodic_snapshot_protocol() -> None:
    import game_python

    game, _policy_seed, anomaly = game_python.run_random(
        players=5, group="B", seed=31, policy_seed=17, max_steps=40
    )
    assert anomaly is not None or game.position() >= 32
    report = research.verify_judgment_isolation(game.record(), [])
    assert report.ok is True
    assert report.checked_positions == game.position() + 1
    assert report.checked_seats == 5


def test_verify_judgment_isolation_detects_tampered_observation_and_future_public_id() -> (
    None
):
    import copy

    import game_python

    record_text, judgments = _build_group_b_record_and_judgments()
    replay = game_python.load_record(record_text)
    observations = [
        [replay.at(pos).observe(seat) for seat in range(5)]
        for pos in range(replay.position() + 1)
    ]

    # Inject a judgment field into an observation
    tampered_field_obs = copy.deepcopy(observations)
    tampered_field_obs[2][0]["identity_probs"] = {"1": {"Hitler": 1.0}}
    with pytest.raises(research.IsolationViolation, match="identity_probs"):
        research.verify_judgment_isolation(
            record_text, judgments, observations=tampered_field_obs
        )

    # Inject a not_applicable marker into an observation
    tampered_na_obs = copy.deepcopy(observations)
    tampered_na_obs[2][1]["public"]["marker"] = research.not_applicable("leaked")
    with pytest.raises(research.IsolationViolation, match="not_applicable"):
        research.verify_judgment_isolation(
            record_text, judgments, observations=tampered_na_obs
        )

    # Tamper a judgment to claim a future public_id greater than record at position 2
    bad_logger = research.JudgmentLogger()
    bad_logger.log_sequential_message(
        position=2,
        public_id=999,
        election=1,
        event_kind="Spoken",
        provider_before=lambda _s: _na_fields(),
        provider_after=lambda _s: _full_fields(0.5),
        seats=[0],
    )
    with pytest.raises(research.IsolationViolation, match="public_id"):
        research.verify_judgment_isolation(record_text, list(bad_logger.records))

    # Inject a sidecar key into a record header line directly
    import json
    import zlib

    lines = record_text.splitlines()
    header = json.loads(lines[0])
    header.pop("crc32", None)
    header["government_eval"] = 0.7
    body = json.dumps(header, separators=(",", ":"))
    crc = zlib.crc32(body.encode("utf-8")) & 0xFFFFFFFF
    tampered_record = "\n".join([f'{body[:-1]},"crc32":{crc}}}', *lines[1:]]) + "\n"
    with pytest.raises(research.IsolationViolation, match="government_eval"):
        research.verify_judgment_isolation(tampered_record, judgments)

    # Future judgment at a position beyond record length is hidden on rewind
    # and rejected as out-of-range by verify_judgment_isolation
    future_logger = research.JudgmentLogger()
    future_logger.log_sequential_message(
        position=replay.position() + 5,
        public_id=999,
        election=9,
        event_kind="Spoken",
        provider_before=lambda _s: _na_fields(),
        provider_after=lambda _s: _full_fields(0.5),
        seats=[0],
    )
    rewound = research.player_view_at(
        record_text,
        [*judgments, *future_logger.records],
        position=2,
        seat=0,
    )
    assert all(j.position <= 2 for j in rewound.own_judgments)
    with pytest.raises(research.IsolationViolation, match="beyond record length"):
        research.verify_judgment_isolation(record_text, list(future_logger.records))
