import json
import subprocess
import sys
from pathlib import Path


def test_replay_anomaly_from_exited_process(tmp_path: Path) -> None:
    path = tmp_path / "failure.json"
    subprocess.run(
        [
            sys.executable,
            "-c",
            """
import json, sys
from pathlib import Path
from game_python import run_random
game, policy, failure = run_random(8, seed=7, policy_seed=19, max_steps=35)
assert game.outcome() is None and policy == 19
Path(sys.argv[1]).write_text(json.dumps(failure), encoding="utf-8")
""",
            str(path),
        ],
        check=True,
    )
    from game_python import load_record, restore, run_random

    failure = json.loads(path.read_text(encoding="utf-8"))
    assert failure["actual"].startswith("StepLimit")
    assert failure["expected"] == "Terminal"
    assert failure["rules"] == 1
    assert failure["position"] == 35
    replay = load_record(failure["record"])
    prefix = replay.from_start(35)
    assert prefix.outcome() is None
    assert restore(replay.at(35).snapshot()).record() == failure["record"]
    game, policy, anomaly = run_random(
        8, seed=failure["seed"], policy_seed=failure["policy_seed"]
    )
    assert anomaly is None and game.is_terminal() and policy == 19
    assert load_record(game.record()).at(35).record() == prefix.record()


def test_run_random_accepts_explicit_none_max_steps_and_policy_seed() -> None:
    from game_python import run_random

    game, policy, anomaly = run_random(5, seed=7, policy_seed=None, max_steps=None)
    assert anomaly is None and game.is_terminal() and isinstance(policy, int)


def test_group_b_run_random_uses_group_default_max_steps_and_reproduces() -> None:
    from helpers import make_protocol

    from game_python import load_record, run_random

    relaxed = make_protocol(nomination_rounds=3, voting_rounds=6, executive_rounds=6)
    game, policy_seed, anomaly = run_random(
        9, group="B", seed=7, policy_seed=19, protocol=relaxed, max_steps=None
    )
    assert anomaly is None and game.is_terminal() and policy_seed == 19
    assert game.position() > 512

    repeated, _, rep_anomaly = run_random(
        9, group="B", seed=7, policy_seed=19, protocol=relaxed
    )
    assert rep_anomaly is None and repeated.record() == game.record()

    cut, _, failure = run_random(
        7, group="B", seed=55, policy_seed=99, protocol=None, max_steps=15
    )
    assert failure is not None
    assert cut.outcome() is None
    assert failure["group"] == "B"
    assert failure["cause"] == "StepLimit"
    assert failure["position"] == 15
    header = json.loads(failure["record"].splitlines()[0])
    assert header["version"] == 2
    assert load_record(failure["record"]).at(15).record() == cut.record()
