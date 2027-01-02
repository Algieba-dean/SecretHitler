"""Isolation checks and omniscient-to-player view rewind verification."""

from __future__ import annotations

import json
from collections.abc import Sequence
from dataclasses import dataclass
from typing import Any, Final

import game_python

from ._validation import require_plain_int
from .judgments import (
    FORBIDDEN_BATCH_ORDER_KEYS,
    JUDGMENT_FIELDS,
    JudgmentRecord,
    is_not_applicable,
)

SIDECAR_ONLY_KEYS: Final[frozenset[str]] = frozenset(
    {
        *JUDGMENT_FIELDS,
        "event_scope",
        "batch_size",
        "timing",
        "schema_version",
        "not_applicable",
        *FORBIDDEN_BATCH_ORDER_KEYS,
    }
)


class IsolationViolation(ValueError):
    """Raised when sidecar judgment data leaks across seats, time, or core records."""


@dataclass(frozen=True, slots=True)
class PlayerJudgmentView:
    """Authoritative player view at a position paired only with that seat's past judgments."""

    position: int
    public_id: int | None
    election: int | None
    seat: int
    observation: dict[str, Any]
    own_judgments: tuple[JudgmentRecord, ...]


@dataclass(frozen=True, slots=True)
class IsolationReport:
    """Summary returned when sidecar judgment isolation verification succeeds."""

    checked_positions: int
    checked_seats: int
    judgment_count: int
    ok: bool


_ALLOWED_DECK_ESTIMATE_KEYS: Final[frozenset[str]] = frozenset(
    {
        "protocol.enabled_categories.deck_estimate",
        "snapshot.protocol.enabled_categories.deck_estimate",
        "snapshot.game.comm.protocol.enabled_categories.deck_estimate",
    }
)


def _scan_for_sidecar_leaks(
    obj: object,
    path: str,
    *,
    relative_path: str = "",
    allow_protocol_deck_estimate: bool = False,
) -> None:
    if isinstance(obj, dict):
        if is_not_applicable(obj):
            raise IsolationViolation(f"not_applicable marker leaked at {path}")
        for key, value in obj.items():
            child_path = f"{path}.{key}"
            child_rel = f"{relative_path}.{key}" if relative_path else str(key)
            if (
                allow_protocol_deck_estimate
                and child_rel in _ALLOWED_DECK_ESTIMATE_KEYS
                and type(value) is bool
            ):
                continue
            if key in SIDECAR_ONLY_KEYS:
                raise IsolationViolation(
                    f"sidecar judgment key {key!r} leaked at {child_path}"
                )
            _scan_for_sidecar_leaks(
                value,
                child_path,
                relative_path=child_rel,
                allow_protocol_deck_estimate=allow_protocol_deck_estimate,
            )
    elif isinstance(obj, list):
        for idx, item in enumerate(obj):
            _scan_for_sidecar_leaks(
                item,
                f"{path}[{idx}]",
                relative_path=f"{relative_path}[]",
                allow_protocol_deck_estimate=allow_protocol_deck_estimate,
            )


def _extract_discussion_cursor(
    observation: dict[str, Any],
) -> tuple[int | None, int | None]:
    discussion = observation.get("public", {}).get("discussion")
    if discussion is None:
        return None, None
    return discussion["public_id"], discussion["election"]


def player_view_at(
    record_text: str,
    judgments: Sequence[JudgmentRecord],
    position: int,
    seat: int,
    *,
    requested_judgment_seat: int | None = None,
) -> PlayerJudgmentView:
    """Rewind a record to ``position`` and expose only ``seat``'s non-future state."""
    if type(record_text) is not str:
        raise ValueError("record_text must be str")
    checked_pos = require_plain_int(position, "position", min_value=0)
    checked_seat = require_plain_int(seat, "seat", min_value=0)
    checked_req_seat = require_plain_int(
        requested_judgment_seat, "requested_judgment_seat", min_value=0, allow_none=True
    )
    assert checked_pos is not None and checked_seat is not None

    if checked_req_seat is not None and checked_req_seat != checked_seat:
        raise IsolationViolation(
            f"player view for seat {checked_seat} cannot access judgments "
            f"for other seat {checked_req_seat}"
        )

    replay = game_python.load_record(record_text)
    game = replay.at(checked_pos)
    observation = game.observe(checked_seat)
    _scan_for_sidecar_leaks(
        observation, f"observation[pos={checked_pos},seat={checked_seat}]"
    )

    current_public_id, current_election = _extract_discussion_cursor(observation)
    own_judgments = tuple(
        j
        for j in judgments
        if j.seat == checked_seat
        and j.position <= checked_pos
        and (
            current_public_id is None
            or j.public_id is None
            or j.public_id <= current_public_id
        )
        and (
            current_election is None
            or j.election is None
            or j.election <= current_election
        )
    )
    return PlayerJudgmentView(
        position=checked_pos,
        public_id=current_public_id,
        election=current_election,
        seat=checked_seat,
        observation=observation,
        own_judgments=own_judgments,
    )


def _scan_record_jsonl(record_text: str) -> None:
    for line_no, line in enumerate(record_text.splitlines()):
        try:
            row = json.loads(line)
        except json.JSONDecodeError as exc:
            raise ValueError(f"record line {line_no} invalid JSON") from exc
        if type(row) is not dict:
            raise ValueError(f"record line {line_no} must be a JSON object")
        _scan_for_sidecar_leaks(
            row,
            f"record[line={line_no}]",
            allow_protocol_deck_estimate=True,
        )


def _verify_replay_observations(
    replay: game_python.Replay,
    players: int,
    observations: Sequence[Sequence[dict[str, Any]]] | None,
) -> dict[int, tuple[int | None, int | None]]:
    max_pos = replay.position()
    if observations is not None and len(observations) != max_pos + 1:
        raise IsolationViolation(
            f"observations length {len(observations)} does not match record length "
            f"{max_pos + 1}"
        )
    cursors: dict[int, tuple[int | None, int | None]] = {}
    for pos in range(max_pos + 1):
        at_game = replay.at(pos)
        from_start_game = replay.from_start(pos)
        if observations is not None and len(observations[pos]) != players:
            raise IsolationViolation(
                f"observations[{pos}] seat count {len(observations[pos])} != {players}"
            )
        for seat in range(players):
            obs = at_game.observe(seat)
            obs_from_start = from_start_game.observe(seat)
            if obs != obs_from_start:
                raise IsolationViolation(
                    f"replay divergence at position {pos}, seat {seat}"
                )
            _scan_for_sidecar_leaks(obs, f"observation[pos={pos},seat={seat}]")
            if observations is not None:
                provided = observations[pos][seat]
                _scan_for_sidecar_leaks(
                    provided, f"provided_observation[pos={pos},seat={seat}]"
                )
                if provided != obs:
                    raise IsolationViolation(
                        f"provided observation mismatches authoritative state at "
                        f"position {pos}, seat {seat}"
                    )
            if seat == 0:
                cursors[pos] = _extract_discussion_cursor(obs)
    return cursors


def _verify_judgment_bounds(
    judgments: Sequence[JudgmentRecord],
    max_pos: int,
    players: int,
    cursors: dict[int, tuple[int | None, int | None]],
) -> None:
    for judgment in judgments:
        if judgment.position > max_pos:
            raise IsolationViolation(
                f"judgment position {judgment.position} is beyond record length "
                f"{max_pos}"
            )
        if judgment.seat >= players:
            raise IsolationViolation(
                f"judgment seat {judgment.seat} is out of range for {players} players"
            )
        auth_pub_id, auth_election = cursors[judgment.position]
        if (
            auth_pub_id is not None
            and judgment.public_id is not None
            and judgment.public_id > auth_pub_id
        ):
            raise IsolationViolation(
                f"judgment at position {judgment.position} claims future public_id "
                f"{judgment.public_id} > {auth_pub_id}"
            )
        if (
            auth_election is not None
            and judgment.election is not None
            and judgment.election > auth_election
        ):
            raise IsolationViolation(
                f"judgment at position {judgment.position} claims future election "
                f"{judgment.election} > {auth_election}"
            )


def _verify_rewind_views(
    record_text: str,
    judgments: Sequence[JudgmentRecord],
    max_pos: int,
    players: int,
    cursors: dict[int, tuple[int | None, int | None]],
) -> None:
    # Simulate omniscient-to-player rewind across every (position, seat).
    for pos in range(max_pos + 1):
        auth_pub_id, _ = cursors[pos]
        for seat in range(players):
            view = player_view_at(record_text, judgments, position=pos, seat=seat)
            for j in view.own_judgments:
                if j.seat != seat:
                    raise IsolationViolation(
                        f"seat {seat} view leaked seat {j.seat} judgment at pos {pos}"
                    )
                if j.position > pos:
                    raise IsolationViolation(
                        f"seat {seat} view leaked future position {j.position} > {pos}"
                    )
                if (
                    auth_pub_id is not None
                    and j.public_id is not None
                    and j.public_id > auth_pub_id
                ):
                    raise IsolationViolation(
                        f"seat {seat} view leaked future public_id "
                        f"{j.public_id} > {auth_pub_id} at pos {pos}"
                    )


def verify_judgment_isolation(
    record_text: str,
    judgments: Sequence[JudgmentRecord],
    *,
    observations: Sequence[Sequence[dict[str, Any]]] | None = None,
) -> IsolationReport:
    """Verify sidecar judgments stay isolated from core records, observations, and rewinds."""
    if type(record_text) is not str:
        raise ValueError("record_text must be str")

    # Scan raw JSONL lines first so unknown sidecar keys fail even with valid CRC32.
    _scan_record_jsonl(record_text)

    replay = game_python.load_record(record_text)
    max_pos = replay.position()
    players = int(replay.at(0).observe(0)["public"]["players"])

    cursors = _verify_replay_observations(replay, players, observations)
    _verify_judgment_bounds(judgments, max_pos, players, cursors)
    _verify_rewind_views(record_text, judgments, max_pos, players, cursors)

    return IsolationReport(
        checked_positions=max_pos + 1,
        checked_seats=players,
        judgment_count=len(judgments),
        ok=True,
    )
