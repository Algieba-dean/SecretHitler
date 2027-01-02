"""Demonstrate Phase 2 Group B end-to-end flow: run, replay, fork, judgments, isolation, metrics."""

import argparse
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

from research import (
    GameMetricInput,
    IsolationViolation,
    JudgmentLogger,
    analyze_game,
    analyze_games,
    metrics_to_flat_rows,
    not_applicable,
    player_view_at,
    read_judgments_jsonl,
    verify_judgment_isolation,
)

from game_python import load_record, run_batch, run_random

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


def _dummy_judgment(
    seat: int,
    *,
    win_rate: float,
    na_reason: str | None = None,
) -> dict[str, Any]:
    return {
        "identity_probs": {
            "liberal": 0.5,
            "fascist": 0.3,
            "hitler": 0.2,
        },
        "claim_credibility": (
            not_applicable(na_reason) if na_reason is not None else {"latest": 0.6}
        ),
        "deck_estimate": {"liberal": 6.0, "fascist": 11.0},
        "government_eval": {"approval": 0.5 + 0.01 * seat},
        "action_win_rates": {"overall": win_rate},
    }


def _find_event_positions(record_text: str) -> tuple[int, int]:
    """Return (first_speak_position, first_ballot_reveal_position)."""
    lines = record_text.splitlines()
    first_speak: int | None = None
    first_reveal: int | None = None
    for line in lines[1:]:
        frame = json.loads(line)
        pos = frame["position"]
        action = frame.get("action")
        if first_speak is None and isinstance(action, dict) and "Speak" in action:
            first_speak = pos
        if first_reveal is None:
            per_seat_events = frame.get("events") or []
            seat0_events = per_seat_events[0] if per_seat_events else []
            for event in seat0_events:
                if isinstance(event, dict) and "Revealed" in event:
                    first_reveal = pos
                    break
        if first_speak is not None and first_reveal is not None:
            return first_speak, first_reveal
    raise RuntimeError("expected at least one Speak and one Revealed event")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output", type=Path, default=Path("target") / "group-b-demo.jsonl"
    )
    parser.add_argument("--seed", type=int, default=31)
    parser.add_argument("--policy-seed", type=int, default=17)
    args = parser.parse_args()

    # 1. Batch run across 5, 6, 7 players in Group B compact mode.
    tasks: dict[str, dict[str, Any]] = {
        f"b-{n}": {
            "players": n,
            "group": "B",
            "protocol": COMPACT_PROTOCOL,
            "seed": args.seed,
            "policy_seed": args.policy_seed,
        }
        for n in (5, 6, 7)
    }
    batch = run_batch(tasks, workers=2, mode="full")
    if batch["anomalies"]:
        raise SystemExit(f"unexpected anomalies: {list(batch['anomalies'])}")

    for task_id, row in batch["results"].items():
        summary = row["summary"]
        print(task_id, summary["outcome"], summary["length"], "actions")

    # 2. Single-game run matches the corresponding batch result deterministically.
    row = batch["results"]["b-7"]
    record_text = batch["records"][row["record_ref"]]
    single_game, single_policy_seed, anomaly = run_random(
        players=7,
        group="B",
        protocol=COMPACT_PROTOCOL,
        seed=args.seed,
        policy_seed=args.policy_seed,
    )
    assert anomaly is None
    assert single_policy_seed == args.policy_seed
    assert single_game.summary() == row["summary"]
    assert single_game.record() == record_text
    print("single-vs-batch parity verified:", single_game.position(), "steps")

    # 3. Save full v2 JSONL record.
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(record_text, encoding="utf-8", newline="\n")

    # 4. Cross-process replay check.
    subprocess.run(
        [
            sys.executable,
            "-c",
            (
                "import json, sys; from pathlib import Path; "
                "from game_python import load_record; "
                "replay = load_record(Path(sys.argv[1]).read_text(encoding='utf-8')); "
                "end = replay.at(replay.position()); "
                "assert end.summary() == json.loads(sys.argv[2]); "
                "print('cross-process replay verified:', end.position(), 'steps')"
            ),
            str(args.output),
            json.dumps(row["summary"]),
        ],
        check=True,
    )

    # 5. Independent fork from the first ChooseDirection / Speak step.
    replay = load_record(record_text)
    checkpoint = replay.at(0)
    branch = checkpoint.fork()
    president = checkpoint.observe(0)["public"]["president"]
    original_action = json.loads(record_text.splitlines()[1])["action"]
    options = branch.legal_actions(president)
    replacement = next(opt for opt in options if opt != original_action)
    branch.step(president, replacement)

    assert checkpoint.position() == 0
    assert branch.position() == 1
    assert (
        replay.at(1).observe(president)["public"]["discussion"]["direction"]
        != (branch.observe(president)["public"]["discussion"]["direction"])
    )
    print(
        "independent fork verified:",
        f"original={original_action}",
        f"branch={replacement}",
    )

    # 6. Sidecar model judgment logging (sequential + simultaneous batch + not_applicable).
    first_speak_pos, first_reveal_pos = _find_event_positions(record_text)
    players = int(replay.at(0).observe(0)["public"]["players"])
    seats = list(range(players))
    speak_disc = replay.at(first_speak_pos).observe(0)["public"]["discussion"]
    reveal_disc = replay.at(first_reveal_pos).observe(0)["public"]["discussion"]

    logger = JudgmentLogger()
    logger.log_sequential_message(
        position=first_speak_pos,
        public_id=speak_disc["public_id"] if speak_disc is not None else None,
        election=speak_disc["election"] if speak_disc is not None else None,
        event_kind="speak",
        provider_before=lambda seat: _dummy_judgment(
            seat, win_rate=0.50, na_reason="no_claim_yet"
        ),
        provider_after=lambda seat: _dummy_judgment(seat, win_rate=0.52),
        seats=seats,
    )
    logger.log_simultaneous_batch(
        position=first_reveal_pos,
        public_id=reveal_disc["public_id"] if reveal_disc is not None else None,
        election=reveal_disc["election"] if reveal_disc is not None else None,
        event_kind="ballots_revealed",
        batch_size=players,
        provider_before=lambda seat: _dummy_judgment(seat, win_rate=0.49),
        provider_after=lambda seat: _dummy_judgment(seat, win_rate=0.55),
        seats=seats,
    )

    judgments_path = args.output.with_suffix(".judgments.jsonl")
    logger.write_jsonl(judgments_path)
    loaded_judgments = read_judgments_jsonl(judgments_path)
    assert len(loaded_judgments) == len(logger.records) == 4 * players
    print(
        "sidecar judgments verified:",
        len(loaded_judgments),
        "records",
        f"(speak_pos={first_speak_pos}, reveal_pos={first_reveal_pos})",
    )

    # 7. Isolation verification & omniscient-to-player view rewind.
    isolation = verify_judgment_isolation(record_text, loaded_judgments)
    assert isolation.ok
    view = player_view_at(
        record_text, loaded_judgments, position=first_speak_pos, seat=0
    )
    assert all(
        j.seat == 0 and j.position <= first_speak_pos for j in view.own_judgments
    )
    try:
        player_view_at(
            record_text,
            loaded_judgments,
            position=first_speak_pos,
            seat=0,
            requested_judgment_seat=1,
        )
    except IsolationViolation:
        pass
    else:
        raise AssertionError("expected IsolationViolation for cross-seat access")
    print(
        "isolation verified:",
        f"positions={isolation.checked_positions}",
        f"seats={isolation.checked_seats}",
        f"judgments={isolation.judgment_count}",
        f"seat0_own_at_speak={len(view.own_judgments)}",
    )

    # 8. Offline Group B communication metrics (single game + batch aggregate).
    report = analyze_game(
        record_text,
        judgments=loaded_judgments,
        game_id="b-7",
        cohort="compact",
        seat_rotation=0,
    )
    agg = analyze_games(
        [
            GameMetricInput(
                record_text=batch["records"][batch["results"][task_id]["record_ref"]],
                judgments=loaded_judgments if task_id == "b-7" else None,
                game_id=task_id,
                cohort="compact",
                seat_rotation=0,
            )
            for task_id in sorted(batch["results"])
        ]
    )
    flat_rows = metrics_to_flat_rows(agg)
    assert len(flat_rows) == 3
    print(
        "metrics verified:",
        f"b-7 claims={report.claims.total_verifiable_claims}",
        f"deceptive={report.claims.deceptive_claims}",
        f"silence={report.silence.active_silence}/{report.silence.eligible_turns}",
        f"refuse={report.silence.explicit_refuse}",
        f"commitments={report.stances_and_commitments.total_commitments}",
        f"trust={report.trust.total_trust_messages}",
        f"batch_games={agg.game_count}",
        f"flat_rows={len(flat_rows)}",
        f"any_flagged={report.covert_signal_flags.any_flagged}",
    )


if __name__ == "__main__":
    main()
