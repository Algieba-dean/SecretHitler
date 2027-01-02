"""Run from the repository root. Full records and diagnostics are private."""

import argparse
import json
from pathlib import Path

from game_python import load_record, run_random

DEFAULT_MAX_STEPS = 512


def play(args: argparse.Namespace):
    game, policy_seed, failure = run_random(
        args.players, seed=args.seed, policy_seed=args.policy_seed
    )
    args.path.write_text(game.record(), encoding="utf-8")
    if failure:
        raise ValueError(
            f"{failure['actual']} at position {game.position()}, prefix saved"
        )
    return {"seed": game.seed(), "policy_seed": policy_seed, "summary": game.summary()}


def view(args: argparse.Namespace):
    replay = load_record(args.path.read_text(encoding="utf-8"))
    return replay.at(args.position).observe(args.seat)


def fork(args: argparse.Namespace):
    text = args.path.read_text(encoding="utf-8")
    replay = load_record(text)
    if not 1 <= args.before <= replay.position():
        raise ValueError(f"action {args.before} outside 1..{replay.position()}")
    if args.output.exists() and args.output.samefile(args.path):
        raise ValueError("choose a separate branch file")

    # Only the trusted controller reads audit rows, after full validation.
    row = json.loads(text.splitlines()[args.before])
    seat = row["seat"]
    checkpoint = replay.at(args.before - 1)
    choices = checkpoint.legal_actions(seat)
    if len(choices) < 2:
        raise ValueError(f"action {args.before} has no alternative")
    branch = checkpoint.fork()
    replacement = next(option for option in choices if option != row["action"])
    branch.step(seat, replacement)

    # A simple deterministic policy always picks its first current legal action.
    players = checkpoint.observe(seat)["public"]["players"]
    for _ in range(DEFAULT_MAX_STEPS):
        if branch.is_terminal():
            break
        for actor in range(players):
            if options := branch.legal_actions(actor):
                branch.step(actor, options[0])
                break
        else:
            raise ValueError(f"no legal action at position {branch.position()}")
    if not branch.is_terminal():
        raise ValueError(f"step limit at position {branch.position()}")
    args.output.write_text(branch.record(), encoding="utf-8")
    return {
        "before": args.before,
        "seat": seat,
        "old": row["action"],
        "new": replacement,
        "original": replay.from_start(replay.position()).summary(),
        "branch": branch.summary(),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)
    start = commands.add_parser("play")
    start.add_argument("path", type=Path)
    start.add_argument("--players", type=int, default=7)
    start.add_argument("--seed", type=int)
    start.add_argument("--policy-seed", type=int)
    start.set_defaults(run=play)
    split = commands.add_parser("fork")
    split.add_argument("path", type=Path)
    split.add_argument("output", type=Path)
    split.add_argument("--before", type=int, default=3)
    split.set_defaults(run=fork)
    show = commands.add_parser("view")
    show.add_argument("path", type=Path)
    show.add_argument("--seat", type=int, required=True)
    show.add_argument("--position", type=int, required=True)
    show.set_defaults(run=view)
    args = parser.parse_args()
    try:
        print(json.dumps(args.run(args)))
    except (OSError, ValueError, OverflowError) as error:
        parser.error(str(error))
