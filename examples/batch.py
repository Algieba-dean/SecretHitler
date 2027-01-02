"""Run one random A game per table size. Only failures write private data."""

import argparse
import json
from pathlib import Path
from uuid import uuid4

from game_python import load_record, run_batch

DEFAULT_MAX_STEPS = 512


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--max-steps", type=int, default=DEFAULT_MAX_STEPS)
    args = parser.parse_args()
    tasks = {
        f"table-{n}": {"players": n, "max_steps": args.max_steps} for n in range(5, 11)
    }
    batch = run_batch(tasks, workers=3, mode="full")
    if failures := batch["anomalies"]:
        path = Path("target") / f"batch-{uuid4().hex}.json"
        path.parent.mkdir(exist_ok=True)
        path.write_text(json.dumps(failures), encoding="utf-8")
        raise SystemExit(f"{len(failures)} anomalies saved to {path}")

    for task_id, row in batch["results"].items():
        summary = row["summary"]
        print(task_id, summary["outcome"], summary["length"], "actions")

    row = batch["results"]["table-7"]
    replay = load_record(batch["records"][row["record_ref"]])
    assert replay.at(replay.position()).summary() == row["summary"]
    print("table-7 replay verified")


if __name__ == "__main__":
    main()
