"""Demonstrate Group B batch runs, v2 record saving, cross-process replay, and fork."""

import argparse
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

from game_python import load_record, run_batch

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


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output", type=Path, default=Path("target") / "group-b-demo.jsonl"
    )
    parser.add_argument("--seed", type=int, default=31)
    parser.add_argument("--policy-seed", type=int, default=17)
    args = parser.parse_args()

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

    row = batch["results"]["b-7"]
    record_text = batch["records"][row["record_ref"]]
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(record_text, encoding="utf-8")

    # Cross-process replay check.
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

    # Independent fork from the first ChooseDirection / Speak step.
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


if __name__ == "__main__":
    main()
