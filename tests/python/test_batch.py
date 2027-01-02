import json
import subprocess
import sys
from pathlib import Path
from typing import Any

from game_python import load_record, restore, run_batch, run_random


def test_batch_preserves_single_games_and_replay_across_schedules() -> None:
    tasks: dict[str, dict[str, Any]] = {
        str(n): {"players": n, "seed": 31, "policy_seed": 17} for n in range(5, 11)
    }
    compact = run_batch(tasks, workers=1)
    full = run_batch(dict(reversed(tasks.items())), workers=3, mode="full")
    assert compact["records"] == {}
    assert compact["anomalies"] == full["anomalies"] == {}
    assert run_batch(tasks, workers=2, mode="full") == full
    for key, config in tasks.items():
        game, _, failure = run_random(**config)
        assert failure is None and game.is_terminal()
        row = full["results"][key]
        assert row["summary"] == game.summary()
        assert compact["results"][key] == {**row, "record_ref": None}
        text = full["records"][row["record_ref"]]
        assert text == game.record()
        replay = load_record(text)
        assert restore(replay.at(2).snapshot()).position() == 2
        assert replay.at(replay.position()).outcome() == game.outcome()


def test_generated_tasks_can_be_rerun_with_their_own_seeds() -> None:
    batch = run_batch(players=7, games=5, workers=2)
    assert batch["anomalies"] == {}
    assert set(batch["results"]) == {str(i) for i in range(5)}
    for row in batch["results"].values():
        single, _, failure = run_random(
            7, seed=row["seed"], policy_seed=row["policy_seed"]
        )
        assert failure is None
        assert single.summary() == row["summary"]


def test_summary_retains_interrupted_games_and_explicit_opening() -> None:
    game, _, _ = run_random(6, seed=7, policy_seed=19)
    tasks = {
        "stop": {"players": 6, "opening": game.opening(), "max_steps": 2},
        "unsupported": {"players": 7, "group": "B"},
        "ok": {"players": 8},
    }
    batch = run_batch(tasks, workers=2)
    assert set(batch["results"]) == {"ok"}
    assert batch["anomalies"]["unsupported"]["actual"] == "Group"
    failure = batch["anomalies"]["stop"]
    replay = load_record(failure["record"])
    assert replay.position() == 2
    assert replay.at(0).opening() == game.opening()
    _, _, retry = run_random(
        6,
        opening=game.opening(),
        seed=failure["seed"],
        policy_seed=failure["policy_seed"],
        max_steps=2,
    )
    assert retry == failure


def test_example_keeps_diagnostics_after_process_exit(tmp_path: Path) -> None:
    script = Path(__file__).resolve().parents[2] / "examples" / "batch.py"
    process = subprocess.run(
        [sys.executable, str(script), "--max-steps", "2"], cwd=tmp_path, check=False
    )
    assert process.returncode == 1
    (diagnostics,) = tmp_path.glob("target/batch-*.json")
    failures = json.loads(diagnostics.read_text(encoding="utf-8"))
    assert len(failures) == 6
    for failure in failures.values():
        assert isinstance(failure["policy_seed"], int)
        assert load_record(failure["record"]).at(2).seed() == failure["seed"]


def test_run_batch_accepts_explicit_none_workers() -> None:
    batch = run_batch(players=5, games=2, workers=None)
    assert batch["anomalies"] == {}
    assert set(batch["results"]) == {"0", "1"}
