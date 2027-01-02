import json
import subprocess
import sys
from pathlib import Path

from game_python import load_record

EXAMPLE = Path(__file__).resolve().parents[2] / "examples" / "replay.py"


def test_random_session_saved_by_another_process(tmp_path: Path):
    path = tmp_path / "对局.jsonl"
    result = json.loads(
        subprocess.check_output(
            [
                sys.executable,
                EXAMPLE,
                "play",
                path,
                "--players",
                "7",
                "--seed",
                "7",
                "--policy-seed",
                "19",
            ]
        )
    )
    replay = load_record(path.read_text(encoding="utf-8"))
    end = replay.at(replay.position())
    assert end.is_terminal()
    assert result == {"seed": 7, "policy_seed": 19, "summary": end.summary()}


def test_fork_changes_one_secret_vote_then_plays_to_completion(tmp_path: Path):
    path = tmp_path / "source.jsonl"
    branch = tmp_path / "branch.jsonl"
    subprocess.check_call(
        [sys.executable, EXAMPLE, "play", path, "--seed", "7", "--policy-seed", "19"]
    )
    source = path.read_text(encoding="utf-8")
    result = json.loads(
        subprocess.check_output(
            [sys.executable, EXAMPLE, "fork", path, branch, "--before", "3"]
        )
    )
    old = load_record(source)
    new = load_record(branch.read_text(encoding="utf-8"))
    assert new.at(2).snapshot() == old.at(2).snapshot()
    assert new.at(3).observe(1) != old.at(3).observe(1)
    assert new.at(3).observe(2) == old.at(3).observe(2)
    assert new.at(new.position()).is_terminal()
    assert result["branch"] == new.at(new.position()).summary()
    assert result["original"] == old.from_start(old.position()).summary()
    assert path.read_text(encoding="utf-8") == source


def test_view_shows_only_one_voters_memory_and_reports_bad_positions(tmp_path: Path):
    path = tmp_path / "source.jsonl"
    subprocess.check_call(
        [sys.executable, EXAMPLE, "play", path, "--seed", "7", "--policy-seed", "19"]
    )
    command = [sys.executable, EXAMPLE, "view", path, "--seat", "1", "--position"]
    view = json.loads(subprocess.check_output([*command, "2"]))
    assert set(view) == {
        "seat",
        "public",
        "known_roles",
        "history",
        "hand",
        "legal_actions",
    }
    assert view["legal_actions"] == [{"Vote": "Yes"}, {"Vote": "No"}]
    assert view["seat"] == 1
    assert len(view["history"]) == 1
    assert "Nominated" in view["history"][0]
    failure = subprocess.run([*command, "9999"], capture_output=True, check=False)
    assert failure.returncode != 0
    assert b"record position 9999" in failure.stderr
    assert not failure.stdout
