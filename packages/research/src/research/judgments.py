"""Sidecar model judgment logger and strict JSONL serialization."""

from __future__ import annotations

import json
import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Final, Literal, TypedDict, TypeGuard

SCHEMA_VERSION: Final[int] = 1

JUDGMENT_FIELDS: Final[tuple[str, ...]] = (
    "identity_probs",
    "claim_credibility",
    "deck_estimate",
    "government_eval",
    "action_win_rates",
)

FORBIDDEN_BATCH_ORDER_KEYS: Final[frozenset[str]] = frozenset(
    {
        "batch_index",
        "item_index",
        "intra_batch_order",
        "ballot_order",
        "reveal_order",
    }
)

Timing = Literal["before", "after"]
EventScope = Literal["message", "batch"]
ScalarValue = str | int | float | bool | None


class NotApplicableMarker(TypedDict):
    status: Literal["not_applicable"]
    reason: str


NOT_APPLICABLE: Final[NotApplicableMarker] = {
    "status": "not_applicable",
    "reason": "not_applicable",
}

type JudgmentValue = float | dict[str, JudgmentValue] | NotApplicableMarker
type JudgmentKey = tuple[int, int | None, int | None, Timing, int]
type JudgmentProvider = Callable[[int], Mapping[str, Any]]

_REQUIRED_RECORD_KEYS: Final[frozenset[str]] = frozenset(
    {
        "schema_version",
        "position",
        "public_id",
        "election",
        "timing",
        "seat",
        "event_kind",
        "event_scope",
        "batch_size",
        *JUDGMENT_FIELDS,
    }
)


def _require_plain_int(
    value: object,
    name: str,
    *,
    min_value: int = 0,
    allow_none: bool = False,
) -> int | None:
    if value is None and allow_none:
        return None
    if type(value) is not int:
        raise ValueError(f"{name} must be a plain int, got {type(value).__name__}")
    if value < min_value:
        raise ValueError(f"{name} must be >= {min_value}, got {value}")
    return value


def _require_nonempty_str(value: object, name: str) -> str:
    if type(value) is not str or not value.strip():
        raise ValueError(f"{name} must be a non-empty str")
    return value


def _validate_seats(seats: Sequence[int]) -> list[int]:
    if not seats:
        raise ValueError("seats must be non-empty")
    validated: list[int] = []
    seen: set[int] = set()
    for seat in seats:
        checked = _require_plain_int(seat, "seat", min_value=0)
        assert checked is not None
        if checked in seen:
            raise ValueError(f"duplicate seat {checked}")
        seen.add(checked)
        validated.append(checked)
    return validated


def not_applicable(reason: str) -> NotApplicableMarker:
    """Create an explicit non-applicable prediction marker."""
    return {
        "status": "not_applicable",
        "reason": _require_nonempty_str(reason, "reason"),
    }


def is_not_applicable(value: object) -> TypeGuard[NotApplicableMarker]:
    """Return True when ``value`` is a valid explicit non-applicable marker."""
    if type(value) is not dict:
        return False
    if set(value.keys()) != {"status", "reason"}:
        return False
    return (
        value.get("status") == "not_applicable"
        and type(value.get("reason")) is str
        and bool(value["reason"].strip())
    )


def _validate_value(value: object, field_name: str) -> JudgmentValue:
    if value is None:
        raise ValueError(
            f"{field_name} cannot be None; use not_applicable(reason) instead"
        )
    if type(value) is bool:
        raise ValueError(f"{field_name} cannot be a bool")
    if type(value) is int or type(value) is float:
        numeric = float(value)
        if not math.isfinite(numeric):
            raise ValueError(f"{field_name} must be finite, got {value!r}")
        return numeric
    if type(value) is dict:
        if "status" in value:
            if not is_not_applicable(value):
                raise ValueError(
                    f"{field_name} has invalid not_applicable marker: {value!r}"
                )
            return {
                "status": "not_applicable",
                "reason": value["reason"],
            }
        normalized: dict[str, JudgmentValue] = {}
        for k, v in value.items():
            if type(k) is not str:
                raise ValueError(
                    f"{field_name} keys must be str, got {type(k).__name__}"
                )
            normalized[k] = _validate_value(v, f"{field_name}.{k}")
        return normalized
    raise ValueError(
        f"{field_name} must be a finite number, mapping, or not_applicable marker; "
        f"got {type(value).__name__}"
    )


def _extract_fields(payload: object) -> dict[str, JudgmentValue]:
    if not isinstance(payload, Mapping):
        raise TypeError(
            f"prediction provider must return a mapping, got {type(payload).__name__}"
        )
    keys = set(payload.keys())
    expected = set(JUDGMENT_FIELDS)
    if keys != expected:
        missing = sorted(expected - keys)
        extra = sorted(str(k) for k in (keys - expected))
        raise ValueError(
            f"prediction fields mismatch: missing={missing}, extra={extra}"
        )
    return {name: _validate_value(payload[name], name) for name in JUDGMENT_FIELDS}


@dataclass(frozen=True, slots=True)
class JudgmentRecord:
    """Single sidecar model judgment entry for one seat and timing."""

    schema_version: int
    position: int
    public_id: int | None
    election: int | None
    timing: Timing
    seat: int
    event_kind: str
    event_scope: EventScope
    batch_size: int | None
    identity_probs: JudgmentValue
    claim_credibility: JudgmentValue
    deck_estimate: JudgmentValue
    government_eval: JudgmentValue
    action_win_rates: JudgmentValue

    @property
    def key(self) -> JudgmentKey:
        return (self.position, self.public_id, self.election, self.timing, self.seat)

    def to_dict(self) -> dict[str, Any]:
        return {
            "schema_version": self.schema_version,
            "position": self.position,
            "public_id": self.public_id,
            "election": self.election,
            "timing": self.timing,
            "seat": self.seat,
            "event_kind": self.event_kind,
            "event_scope": self.event_scope,
            "batch_size": self.batch_size,
            "identity_probs": self.identity_probs,
            "claim_credibility": self.claim_credibility,
            "deck_estimate": self.deck_estimate,
            "government_eval": self.government_eval,
            "action_win_rates": self.action_win_rates,
        }

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> JudgmentRecord:
        if not isinstance(data, Mapping):
            raise TypeError("judgment record must be a mapping")
        keys = set(data.keys())
        forbidden = sorted(FORBIDDEN_BATCH_ORDER_KEYS & keys)
        if forbidden:
            raise ValueError(
                f"fabricated intra-batch ordering keys are forbidden: {forbidden}"
            )
        if keys != _REQUIRED_RECORD_KEYS:
            missing = sorted(_REQUIRED_RECORD_KEYS - keys)
            extra = sorted(str(k) for k in (keys - _REQUIRED_RECORD_KEYS))
            raise ValueError(
                f"judgment record schema mismatch: missing={missing}, extra={extra}"
            )

        schema_version = _require_plain_int(
            data["schema_version"], "schema_version", min_value=1
        )
        assert schema_version is not None
        if schema_version != SCHEMA_VERSION:
            raise ValueError(f"unsupported judgment schema_version: {schema_version}")

        position = _require_plain_int(data["position"], "position", min_value=0)
        assert position is not None
        public_id = _require_plain_int(
            data["public_id"], "public_id", min_value=0, allow_none=True
        )
        election = _require_plain_int(
            data["election"], "election", min_value=1, allow_none=True
        )
        seat = _require_plain_int(data["seat"], "seat", min_value=0)
        assert seat is not None
        event_kind = _require_nonempty_str(data["event_kind"], "event_kind")

        timing = data["timing"]
        if timing not in ("before", "after"):
            raise ValueError(f"timing must be 'before' or 'after', got {timing!r}")

        event_scope = data["event_scope"]
        if event_scope not in ("message", "batch"):
            raise ValueError(
                f"event_scope must be 'message' or 'batch', got {event_scope!r}"
            )

        raw_batch_size = data["batch_size"]
        if event_scope == "message":
            if raw_batch_size is not None:
                raise ValueError("batch_size must be None for event_scope='message'")
            batch_size: int | None = None
        else:
            batch_size = _require_plain_int(raw_batch_size, "batch_size", min_value=1)

        fields = {name: _validate_value(data[name], name) for name in JUDGMENT_FIELDS}
        return cls(
            schema_version=schema_version,
            position=position,
            public_id=public_id,
            election=election,
            timing=timing,
            seat=seat,
            event_kind=event_kind,
            event_scope=event_scope,
            batch_size=batch_size,
            identity_probs=fields["identity_probs"],
            claim_credibility=fields["claim_credibility"],
            deck_estimate=fields["deck_estimate"],
            government_eval=fields["government_eval"],
            action_win_rates=fields["action_win_rates"],
        )


def _reject_duplicate_keys(records: Sequence[JudgmentRecord]) -> None:
    seen: set[JudgmentKey] = set()
    for record in records:
        if record.key in seen:
            raise ValueError(f"duplicate judgment key: {record.key}")
        seen.add(record.key)


class JudgmentLogger:
    """In-memory collector for sidecar model judgment records."""

    def __init__(self) -> None:
        self._records: list[JudgmentRecord] = []
        self._keys: set[JudgmentKey] = set()

    @property
    def records(self) -> tuple[JudgmentRecord, ...]:
        return tuple(self._records)

    def _append_group(
        self,
        *,
        position: int,
        public_id: int | None,
        election: int | None,
        event_kind: str,
        event_scope: EventScope,
        batch_size: int | None,
        provider_before: JudgmentProvider,
        provider_after: JudgmentProvider,
        seats: Sequence[int],
    ) -> list[JudgmentRecord]:
        checked_pos = _require_plain_int(position, "position", min_value=0)
        assert checked_pos is not None
        checked_public_id = _require_plain_int(
            public_id, "public_id", min_value=0, allow_none=True
        )
        checked_election = _require_plain_int(
            election, "election", min_value=1, allow_none=True
        )
        checked_kind = _require_nonempty_str(event_kind, "event_kind")
        checked_seats = _validate_seats(seats)
        if not callable(provider_before) or not callable(provider_after):
            raise TypeError("provider_before and provider_after must be callable")

        staged: list[JudgmentRecord] = []
        staged_keys: set[JudgmentKey] = set()
        phases: tuple[tuple[Timing, JudgmentProvider], ...] = (
            ("before", provider_before),
            ("after", provider_after),
        )
        for timing, provider in phases:
            for seat in checked_seats:
                fields = _extract_fields(provider(seat))
                record = JudgmentRecord(
                    schema_version=SCHEMA_VERSION,
                    position=checked_pos,
                    public_id=checked_public_id,
                    election=checked_election,
                    timing=timing,
                    seat=seat,
                    event_kind=checked_kind,
                    event_scope=event_scope,
                    batch_size=batch_size,
                    identity_probs=fields["identity_probs"],
                    claim_credibility=fields["claim_credibility"],
                    deck_estimate=fields["deck_estimate"],
                    government_eval=fields["government_eval"],
                    action_win_rates=fields["action_win_rates"],
                )
                if record.key in self._keys or record.key in staged_keys:
                    raise ValueError(f"duplicate judgment key: {record.key}")
                staged_keys.add(record.key)
                staged.append(record)

        self._keys.update(staged_keys)
        self._records.extend(staged)
        return staged

    def log_sequential_message(
        self,
        position: int,
        public_id: int | None,
        election: int | None,
        event_kind: str,
        provider_before: JudgmentProvider,
        provider_after: JudgmentProvider,
        seats: Sequence[int],
    ) -> list[JudgmentRecord]:
        """Log one before and one after record per seat for a single public event."""
        return self._append_group(
            position=position,
            public_id=public_id,
            election=election,
            event_kind=event_kind,
            event_scope="message",
            batch_size=None,
            provider_before=provider_before,
            provider_after=provider_after,
            seats=seats,
        )

    def log_simultaneous_batch(
        self,
        position: int,
        public_id: int | None,
        election: int | None,
        event_kind: str,
        batch_size: int,
        provider_before: JudgmentProvider,
        provider_after: JudgmentProvider,
        seats: Sequence[int],
    ) -> list[JudgmentRecord]:
        """Log exactly one before and one after group for a simultaneous batch."""
        checked_batch_size = _require_plain_int(batch_size, "batch_size", min_value=1)
        assert checked_batch_size is not None
        return self._append_group(
            position=position,
            public_id=public_id,
            election=election,
            event_kind=event_kind,
            event_scope="batch",
            batch_size=checked_batch_size,
            provider_before=provider_before,
            provider_after=provider_after,
            seats=seats,
        )

    def to_jsonl(self) -> str:
        return dump_judgments_jsonl(self._records)

    def write_jsonl(self, path: Path | str) -> None:
        write_judgments_jsonl(self._records, path)

    def to_flat_rows(self) -> list[dict[str, ScalarValue]]:
        return to_flat_rows(self._records)


def dump_judgments_jsonl(records: Sequence[JudgmentRecord]) -> str:
    """Serialize judgment records as canonical UTF-8 JSONL with LF endings."""
    _reject_duplicate_keys(records)
    lines = [
        json.dumps(
            record.to_dict(),
            separators=(",", ":"),
            sort_keys=True,
            allow_nan=False,
        )
        for record in records
    ]
    return "".join(f"{line}\n" for line in lines)


def parse_judgments_jsonl(text: str) -> list[JudgmentRecord]:
    """Parse and strictly validate sidecar judgment records from JSONL text."""
    if type(text) is not str:
        raise ValueError("JSONL text must be str")
    records: list[JudgmentRecord] = []
    for line_no, line in enumerate(text.splitlines(), start=1):
        if not line.strip():
            raise ValueError(f"judgment JSONL line {line_no} is empty")
        try:
            raw = json.loads(line)
        except json.JSONDecodeError as exc:
            raise ValueError(f"judgment JSONL line {line_no} invalid JSON") from exc
        if type(raw) is not dict:
            raise ValueError(f"judgment JSONL line {line_no} must be a JSON object")
        try:
            records.append(JudgmentRecord.from_dict(raw))
        except ValueError as exc:
            raise ValueError(f"judgment JSONL line {line_no}: {exc}") from exc
    _reject_duplicate_keys(records)
    return records


def write_judgments_jsonl(records: Sequence[JudgmentRecord], path: Path | str) -> None:
    """Write judgment records to a UTF-8 LF JSONL file."""
    Path(path).write_text(dump_judgments_jsonl(records), encoding="utf-8", newline="\n")


def read_judgments_jsonl(path: Path | str) -> list[JudgmentRecord]:
    """Read and validate judgment records from a UTF-8 JSONL file."""
    return parse_judgments_jsonl(Path(path).read_text(encoding="utf-8"))


def to_flat_rows(records: Sequence[JudgmentRecord]) -> list[dict[str, ScalarValue]]:
    """Export judgment records to flat, scalar-only rows suitable for Parquet/DuckDB."""
    _reject_duplicate_keys(records)
    rows: list[dict[str, ScalarValue]] = []
    for record in records:
        row: dict[str, ScalarValue] = {
            "schema_version": record.schema_version,
            "position": record.position,
            "public_id": record.public_id,
            "election": record.election,
            "timing": record.timing,
            "seat": record.seat,
            "event_kind": record.event_kind,
            "event_scope": record.event_scope,
            "batch_size": record.batch_size,
        }
        for name in JUDGMENT_FIELDS:
            value = getattr(record, name)
            if is_not_applicable(value):
                row[f"{name}_status"] = "not_applicable"
                row[f"{name}_na_reason"] = value["reason"]
                row[f"{name}_value"] = None
                row[f"{name}_json"] = None
            elif type(value) is float:
                row[f"{name}_status"] = "present"
                row[f"{name}_na_reason"] = None
                row[f"{name}_value"] = value
                row[f"{name}_json"] = None
            else:
                row[f"{name}_status"] = "present"
                row[f"{name}_na_reason"] = None
                row[f"{name}_value"] = None
                row[f"{name}_json"] = json.dumps(
                    value, separators=(",", ":"), sort_keys=True, allow_nan=False
                )
        rows.append(row)
    return rows
