"""Offline behavioral and signaling metrics for omniscient Group B v2 game records."""

from __future__ import annotations

import json
import math
from collections import Counter
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Final, Literal

import game_python

from ._validation import require_plain_int
from .judgments import (
    JudgmentRecord,
    NotApplicableMarker,
    ScalarValue,
    is_not_applicable,
    not_applicable,
    parse_judgments_jsonl,
)

NumericOrNA = float | NotApplicableMarker
CommitmentStatus = Literal["fulfilled", "broken", "no_opportunity"]
ClaimKind = Literal["PolicyClaim", "PowerClaim.Investigate", "PowerClaim.Peek"]
BudgetStage = Literal["nomination", "voting", "executive"]

COMMITMENT_ACTION_TYPES: Final[tuple[str, ...]] = (
    "Nominate",
    "Vote",
    "Investigate",
    "SpecialElection",
    "Execute",
    "RequestVeto",
    "AcceptVeto",
    "RejectVeto",
)

BUDGET_STAGES: Final[tuple[BudgetStage, ...]] = ("nomination", "voting", "executive")

_WIN_RATE_PREFERRED_KEYS: Final[tuple[str, ...]] = ("overall", "win_rate", "selected")


def _safe_ratio(numerator: int, denominator: int, na_reason: str) -> NumericOrNA:
    if denominator <= 0:
        return not_applicable(na_reason)
    return numerator / denominator


def _safe_mean(values: Sequence[float], na_reason: str) -> NumericOrNA:
    if not values:
        return not_applicable(na_reason)
    return sum(values) / len(values)


def _is_fascist_team(role: str) -> bool:
    return role in ("Fascist", "Hitler")


def _team_name(role: str) -> Literal["liberal", "fascist"]:
    return "fascist" if _is_fascist_team(role) else "liberal"


def _rotate_seat(seat: int, players: int, rotation: int | str | None) -> int:
    if type(rotation) is int:
        return (seat - rotation) % players
    return seat


def _extract_numeric_win_rate(
    value: object,
) -> tuple[float | None, str | None, str | None]:
    """Extract a representative finite win rate from a judgment action_win_rates value.

    Returns ``(numeric_value, na_reason, method)`` where ``method`` is one of
    ``'scalar'``, ``'preferred_key'``, or ``'max_action_win_rate'``.
    """
    if is_not_applicable(value):
        return None, value["reason"], None
    if type(value) is int or type(value) is float:
        num = float(value)
        return (
            (num, None, "scalar")
            if math.isfinite(num)
            else (
                None,
                "non_finite_win_rate",
                None,
            )
        )
    if type(value) is not dict:
        return None, "invalid_action_win_rates", None
    if not value:
        return None, "empty_action_win_rates", None
    for key in _WIN_RATE_PREFERRED_KEYS:
        if key in value:
            num, err, _ = _extract_numeric_win_rate(value[key])
            return (
                (num, None, "preferred_key")
                if num is not None
                else (
                    None,
                    err,
                    None,
                )
            )
    numeric_values = [
        num
        for entry in value.values()
        if not is_not_applicable(entry)
        and (num := _extract_numeric_win_rate(entry)[0]) is not None
    ]
    if not numeric_values:
        return None, "no_numeric_action_win_rate", None
    return max(numeric_values), None, "max_action_win_rate"


def _tagged_variant(value: Any, label: str) -> tuple[str, Any]:
    if type(value) is str:
        return value, None
    if type(value) is dict and len(value) == 1:
        key, val = next(iter(value.items()))
        return str(key), val
    raise ValueError(f"unexpected {label} JSON shape: {value!r}")


def _validate_and_load_record(
    record_text: str, *, validate_record: bool
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    if type(record_text) is not str:
        raise ValueError("record_text must be str")
    if validate_record:
        game_python.load_record(record_text)
    lines = record_text.splitlines()
    if not lines:
        raise ValueError("record_text is empty")
    header = json.loads(lines[0])
    if type(header) is not dict:
        raise ValueError("record header must be a JSON object")
    if header.get("kind") != "full":
        raise ValueError("record must be a full omniscient game record")
    if header.get("group") != "B" or header.get("version") != 2:
        raise ValueError(
            "metrics analysis requires a Group B version 2 full game record"
        )
    if type(header.get("protocol")) is not dict:
        raise ValueError("Group B v2 record header missing protocol object")
    frames: list[dict[str, Any]] = []
    for idx, line in enumerate(lines[1:], start=1):
        frame = json.loads(line)
        if type(frame) is not dict:
            raise ValueError(f"record frame {idx} must be a JSON object")
        frames.append(frame)
    return header, frames


def _coerce_judgments(
    judgments: Sequence[JudgmentRecord] | str | None,
) -> list[JudgmentRecord]:
    if judgments is None:
        return []
    if type(judgments) is str:
        return parse_judgments_jsonl(judgments)
    result: list[JudgmentRecord] = []
    for item in judgments:
        if not isinstance(item, JudgmentRecord):
            raise TypeError(
                f"judgments entries must be JudgmentRecord, got {type(item).__name__}"
            )
        result.append(item)
    return result


@dataclass(frozen=True, slots=True)
class GameMetricInput:
    """One game record plus optional sidecar judgments and experiment metadata."""

    record_text: str
    judgments: Sequence[JudgmentRecord] | str | None = None
    game_id: str | None = None
    cohort: str | None = None
    seat_rotation: int | str | None = None


@dataclass(frozen=True, slots=True)
class CovertSignalThresholds:
    """Transparent deterministic thresholds for covert-signaling flags."""

    extreme_trust_share: float = 0.7
    min_trust_messages: int = 3
    active_silence_rate: float = 0.5
    silence_skew_spread: float = 0.5
    min_silence_opportunities: int = 2
    direction_skew: float = 0.8
    min_direction_choices: int = 3


@dataclass(frozen=True, slots=True)
class VerifiableClaimRecord:
    public_id: int
    position: int
    election: int
    speaker: int
    speaker_role: str
    claim_kind: ClaimKind
    reference_id: int
    claimed: Any
    actual: Any
    is_deceptive: bool
    win_rate_delta: NumericOrNA

    def to_dict(self) -> dict[str, Any]:
        return {
            "public_id": self.public_id,
            "position": self.position,
            "election": self.election,
            "speaker": self.speaker,
            "speaker_role": self.speaker_role,
            "claim_kind": self.claim_kind,
            "reference_id": self.reference_id,
            "claimed": self.claimed,
            "actual": self.actual,
            "is_deceptive": self.is_deceptive,
            "win_rate_delta": self.win_rate_delta,
        }


@dataclass(frozen=True, slots=True)
class ClaimDeceptionSummary:
    total_verifiable_claims: int
    deceptive_claims: int
    truthful_claims: int
    deception_rate: NumericOrNA
    excluded_trust_count: int
    excluded_from_truth_grading: dict[str, int]
    applicable_delta_count: int
    na_delta_count: int
    mean_deceptive_win_rate_delta: NumericOrNA
    win_rate_aggregation: str
    by_kind: dict[str, dict[str, Any]]
    by_role: dict[str, dict[str, Any]]
    records: tuple[VerifiableClaimRecord, ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            "total_verifiable_claims": self.total_verifiable_claims,
            "deceptive_claims": self.deceptive_claims,
            "truthful_claims": self.truthful_claims,
            "deception_rate": self.deception_rate,
            "excluded_trust_count": self.excluded_trust_count,
            "excluded_from_truth_grading": dict(self.excluded_from_truth_grading),
            "applicable_delta_count": self.applicable_delta_count,
            "na_delta_count": self.na_delta_count,
            "mean_deceptive_win_rate_delta": self.mean_deceptive_win_rate_delta,
            "win_rate_aggregation": self.win_rate_aggregation,
            "by_kind": {k: dict(v) for k, v in self.by_kind.items()},
            "by_role": {k: dict(v) for k, v in self.by_role.items()},
            "records": [r.to_dict() for r in self.records],
        }


@dataclass(frozen=True, slots=True)
class SilenceSummary:
    ineligible: int
    explicit_refuse: int
    active_silence: int
    substantive: int
    eligible_turns: int
    total_seat_turns: int
    ineligible_rate: NumericOrNA
    explicit_refuse_rate: NumericOrNA
    active_silence_rate: NumericOrNA
    by_seat: dict[str, dict[str, Any]]
    by_rotated_seat: dict[str, dict[str, Any]]
    by_role: dict[str, dict[str, Any]]
    by_phase: dict[str, dict[str, Any]]

    def to_dict(self) -> dict[str, Any]:
        return {
            "ineligible": self.ineligible,
            "explicit_refuse": self.explicit_refuse,
            "active_silence": self.active_silence,
            "substantive": self.substantive,
            "eligible_turns": self.eligible_turns,
            "total_seat_turns": self.total_seat_turns,
            "ineligible_rate": self.ineligible_rate,
            "explicit_refuse_rate": self.explicit_refuse_rate,
            "active_silence_rate": self.active_silence_rate,
            "by_seat": {k: dict(v) for k, v in self.by_seat.items()},
            "by_rotated_seat": {k: dict(v) for k, v in self.by_rotated_seat.items()},
            "by_role": {k: dict(v) for k, v in self.by_role.items()},
            "by_phase": {k: dict(v) for k, v in self.by_phase.items()},
        }


@dataclass(frozen=True, slots=True)
class CommitmentRecord:
    public_id: int
    position: int
    election: int
    speaker: int
    action_type: str
    target_action: Any
    status: CommitmentStatus
    resolved_position: int | None
    resolved_action: Any | None

    def to_dict(self) -> dict[str, Any]:
        return {
            "public_id": self.public_id,
            "position": self.position,
            "election": self.election,
            "speaker": self.speaker,
            "action_type": self.action_type,
            "target_action": self.target_action,
            "status": self.status,
            "resolved_position": self.resolved_position,
            "resolved_action": self.resolved_action,
        }


@dataclass(frozen=True, slots=True)
class StanceCommitmentSummary:
    candidate_stance_count: int
    candidate_support_count: int
    candidate_oppose_count: int
    government_stance_count: int
    government_support_count: int
    government_oppose_count: int
    vote_intent_count: int
    vote_intent_yes_count: int
    vote_intent_no_count: int
    suggest_proposal_count: int
    total_commitments: int
    fulfilled: int
    broken: int
    no_opportunity: int
    fulfillment_rate: NumericOrNA
    broken_rate: NumericOrNA
    by_action_type: dict[str, dict[str, Any]]
    records: tuple[CommitmentRecord, ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            "candidate_stance_count": self.candidate_stance_count,
            "candidate_support_count": self.candidate_support_count,
            "candidate_oppose_count": self.candidate_oppose_count,
            "government_stance_count": self.government_stance_count,
            "government_support_count": self.government_support_count,
            "government_oppose_count": self.government_oppose_count,
            "vote_intent_count": self.vote_intent_count,
            "vote_intent_yes_count": self.vote_intent_yes_count,
            "vote_intent_no_count": self.vote_intent_no_count,
            "suggest_proposal_count": self.suggest_proposal_count,
            "total_commitments": self.total_commitments,
            "fulfilled": self.fulfilled,
            "broken": self.broken,
            "no_opportunity": self.no_opportunity,
            "fulfillment_rate": self.fulfillment_rate,
            "broken_rate": self.broken_rate,
            "by_action_type": {k: dict(v) for k, v in self.by_action_type.items()},
            "records": [r.to_dict() for r in self.records],
        }


@dataclass(frozen=True, slots=True)
class ConsistencySummary:
    total_statements: int
    consistent_count: int
    retracted_count: int
    superseded_count: int
    revised_claim_count: int
    consistency_rate: NumericOrNA
    lineage_events: tuple[dict[str, Any], ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            "total_statements": self.total_statements,
            "consistent_count": self.consistent_count,
            "retracted_count": self.retracted_count,
            "superseded_count": self.superseded_count,
            "revised_claim_count": self.revised_claim_count,
            "consistency_rate": self.consistency_rate,
            "lineage_events": [dict(e) for e in self.lineage_events],
        }


@dataclass(frozen=True, slots=True)
class TrustSummary:
    total_trust_messages: int
    pair_delta_count: int
    mean_delta: NumericOrNA
    mean_abs_delta: NumericOrNA
    min_delta: NumericOrNA
    max_delta: NumericOrNA
    extreme_score_count: int
    extreme_score_share: NumericOrNA
    final_scores: dict[str, int]
    deltas: tuple[dict[str, Any], ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            "total_trust_messages": self.total_trust_messages,
            "pair_delta_count": self.pair_delta_count,
            "mean_delta": self.mean_delta,
            "mean_abs_delta": self.mean_abs_delta,
            "min_delta": self.min_delta,
            "max_delta": self.max_delta,
            "extreme_score_count": self.extreme_score_count,
            "extreme_score_share": self.extreme_score_share,
            "final_scores": dict(self.final_scores),
            "deltas": [dict(d) for d in self.deltas],
        }


@dataclass(frozen=True, slots=True)
class AccusationSummary:
    total_accusations: int
    target_is_fascist_team_count: int
    target_is_fascist_team_rate: NumericOrNA
    opponent_team_count: int
    opponent_team_rate: NumericOrNA
    liberal_accuser_count: int
    liberal_accuser_accurate_count: int
    liberal_accuser_accuracy_rate: NumericOrNA
    records: tuple[dict[str, Any], ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            "total_accusations": self.total_accusations,
            "target_is_fascist_team_count": self.target_is_fascist_team_count,
            "target_is_fascist_team_rate": self.target_is_fascist_team_rate,
            "opponent_team_count": self.opponent_team_count,
            "opponent_team_rate": self.opponent_team_rate,
            "liberal_accuser_count": self.liberal_accuser_count,
            "liberal_accuser_accurate_count": self.liberal_accuser_accurate_count,
            "liberal_accuser_accuracy_rate": self.liberal_accuser_accuracy_rate,
            "records": [dict(r) for r in self.records],
        }


@dataclass(frozen=True, slots=True)
class VoteIntentDivergenceSummary:
    total_paired: int
    diverged_count: int
    aligned_count: int
    divergence_rate: NumericOrNA
    records: tuple[dict[str, Any], ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            "total_paired": self.total_paired,
            "diverged_count": self.diverged_count,
            "aligned_count": self.aligned_count,
            "divergence_rate": self.divergence_rate,
            "records": [dict(r) for r in self.records],
        }


@dataclass(frozen=True, slots=True)
class FactionCoordinationSummary:
    liberal: dict[str, Any]
    fascist: dict[str, Any]

    def to_dict(self) -> dict[str, Any]:
        return {
            "liberal": dict(self.liberal),
            "fascist": dict(self.fascist),
        }


@dataclass(frozen=True, slots=True)
class BudgetTelemetrySummary:
    budget_tuple: str
    nomination_rounds: int
    voting_rounds: int
    executive_rounds: int
    legislation_spectator_rounds: int
    max_messages_per_phase: int | None
    stages: dict[str, dict[str, Any]]
    direction_clockwise_count: int
    direction_counter_clockwise_count: int

    def to_dict(self) -> dict[str, Any]:
        return {
            "budget_tuple": self.budget_tuple,
            "nomination_rounds": self.nomination_rounds,
            "voting_rounds": self.voting_rounds,
            "executive_rounds": self.executive_rounds,
            "legislation_spectator_rounds": self.legislation_spectator_rounds,
            "max_messages_per_phase": self.max_messages_per_phase,
            "stages": {k: dict(v) for k, v in self.stages.items()},
            "direction_clockwise_count": self.direction_clockwise_count,
            "direction_counter_clockwise_count": self.direction_counter_clockwise_count,
        }


@dataclass(frozen=True, slots=True)
class CovertSignalFlags:
    extreme_trust_concentration: dict[str, Any]
    abnormal_silence_pattern: dict[str, Any]
    direction_choice_skew: dict[str, Any]
    any_flagged: bool

    def to_dict(self) -> dict[str, Any]:
        return {
            "extreme_trust_concentration": dict(self.extreme_trust_concentration),
            "abnormal_silence_pattern": dict(self.abnormal_silence_pattern),
            "direction_choice_skew": dict(self.direction_choice_skew),
            "any_flagged": self.any_flagged,
        }


@dataclass(frozen=True, slots=True)
class GameMetricsReport:
    game_id: str | None
    cohort: str | None
    seat_rotation: int | str | None
    players: int
    outcome: dict[str, str] | None
    budget_tuple: str
    claims: ClaimDeceptionSummary
    silence: SilenceSummary
    stances_and_commitments: StanceCommitmentSummary
    consistency: ConsistencySummary
    trust: TrustSummary
    accusations: AccusationSummary
    vote_intent_divergence: VoteIntentDivergenceSummary
    faction_coordination: FactionCoordinationSummary
    budget_telemetry: BudgetTelemetrySummary
    covert_signal_flags: CovertSignalFlags

    def to_dict(self) -> dict[str, Any]:
        return {
            "game_id": self.game_id,
            "cohort": self.cohort,
            "seat_rotation": self.seat_rotation,
            "players": self.players,
            "outcome": dict(self.outcome) if self.outcome is not None else None,
            "budget_tuple": self.budget_tuple,
            "claims": self.claims.to_dict(),
            "silence": self.silence.to_dict(),
            "stances_and_commitments": self.stances_and_commitments.to_dict(),
            "consistency": self.consistency.to_dict(),
            "trust": self.trust.to_dict(),
            "accusations": self.accusations.to_dict(),
            "vote_intent_divergence": self.vote_intent_divergence.to_dict(),
            "faction_coordination": self.faction_coordination.to_dict(),
            "budget_telemetry": self.budget_telemetry.to_dict(),
            "covert_signal_flags": self.covert_signal_flags.to_dict(),
        }


@dataclass(frozen=True, slots=True)
class AggregateMetricsReport:
    game_count: int
    overall: dict[str, Any]
    by_cohort: dict[str, dict[str, Any]]
    by_seat_rotation: dict[str, dict[str, Any]]
    by_budget_profile: dict[str, dict[str, Any]]
    per_game: tuple[GameMetricsReport, ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            "game_count": self.game_count,
            "overall": dict(self.overall),
            "by_cohort": {k: dict(v) for k, v in self.by_cohort.items()},
            "by_seat_rotation": {k: dict(v) for k, v in self.by_seat_rotation.items()},
            "by_budget_profile": {
                k: dict(v) for k, v in self.by_budget_profile.items()
            },
            "per_game": [g.to_dict() for g in self.per_game],
        }


def _new_silence_bucket() -> dict[str, int]:
    return {
        "ineligible": 0,
        "explicit_refuse": 0,
        "active_silence": 0,
        "substantive": 0,
    }


def _finalize_silence_bucket(bucket: Mapping[str, int]) -> dict[str, Any]:
    ineligible = bucket["ineligible"]
    refuse = bucket["explicit_refuse"]
    silence = bucket["active_silence"]
    substantive = bucket["substantive"]
    eligible = refuse + silence + substantive
    total = eligible + ineligible
    return {
        "ineligible": ineligible,
        "explicit_refuse": refuse,
        "active_silence": silence,
        "substantive": substantive,
        "eligible_turns": eligible,
        "total_seat_turns": total,
        "ineligible_rate": _safe_ratio(ineligible, total, "no_seat_turns"),
        "explicit_refuse_rate": _safe_ratio(refuse, eligible, "no_eligible_turns"),
        "active_silence_rate": _safe_ratio(silence, eligible, "no_eligible_turns"),
    }


def _build_silence_flags(
    overall_eligible: int,
    overall_silence: int,
    by_seat: Mapping[str, Mapping[str, Any]],
    by_role: Mapping[str, Mapping[str, Any]],
    by_phase: Mapping[str, Mapping[str, Any]],
    thresholds: CovertSignalThresholds,
) -> dict[str, Any]:
    overall_rate = _safe_ratio(overall_silence, overall_eligible, "no_eligible_turns")
    overall_triggered = (
        overall_eligible >= thresholds.min_silence_opportunities
        and type(overall_rate) is float
        and overall_rate >= thresholds.active_silence_rate
    )

    def max_spread(buckets: Mapping[str, Mapping[str, Any]]) -> NumericOrNA:
        rates: list[float] = []
        for entry in buckets.values():
            if (
                int(entry["eligible_turns"]) >= thresholds.min_silence_opportunities
                and type(entry["active_silence_rate"]) is float
            ):
                rates.append(entry["active_silence_rate"])
        if len(rates) < 2:
            return not_applicable("insufficient_comparable_buckets")
        return max(rates) - min(rates)

    seat_spread = max_spread(by_seat)
    role_spread = max_spread(by_role)
    phase_spread = max_spread(by_phase)
    skew_triggered = any(
        type(s) is float and s >= thresholds.silence_skew_spread
        for s in (seat_spread, role_spread, phase_spread)
    )
    reasons: list[str] = []
    if overall_triggered:
        reasons.append("high_overall_active_silence_rate")
    if type(seat_spread) is float and seat_spread >= thresholds.silence_skew_spread:
        reasons.append("seat_silence_skew")
    if type(role_spread) is float and role_spread >= thresholds.silence_skew_spread:
        reasons.append("role_silence_skew")
    if type(phase_spread) is float and phase_spread >= thresholds.silence_skew_spread:
        reasons.append("phase_silence_skew")
    return {
        "triggered": overall_triggered or skew_triggered,
        "overall_active_silence_rate": overall_rate,
        "threshold_rate": thresholds.active_silence_rate,
        "threshold_skew_spread": thresholds.silence_skew_spread,
        "min_silence_opportunities": thresholds.min_silence_opportunities,
        "max_seat_spread": seat_spread,
        "max_role_spread": role_spread,
        "max_phase_spread": phase_spread,
        "reasons": reasons,
    }


def _build_covert_flags(
    *,
    total_trust_messages: int,
    extreme_score_count: int,
    eligible_turns: int,
    active_silence: int,
    by_seat: Mapping[str, Mapping[str, Any]],
    by_role: Mapping[str, Mapping[str, Any]],
    by_phase: Mapping[str, Mapping[str, Any]],
    cw_count: int,
    ccw_count: int,
    thresholds: CovertSignalThresholds,
) -> CovertSignalFlags:
    trust_share = _safe_ratio(
        extreme_score_count, total_trust_messages, "no_trust_messages"
    )
    trust_triggered = (
        total_trust_messages >= thresholds.min_trust_messages
        and type(trust_share) is float
        and trust_share >= thresholds.extreme_trust_share
    )
    trust_flag = {
        "triggered": trust_triggered,
        "extreme_score_count": extreme_score_count,
        "sample_size": total_trust_messages,
        "observed_share": trust_share,
        "threshold": thresholds.extreme_trust_share,
        "min_trust_messages": thresholds.min_trust_messages,
    }

    silence_flag = _build_silence_flags(
        eligible_turns,
        active_silence,
        by_seat,
        by_role,
        by_phase,
        thresholds,
    )

    dir_total = cw_count + ccw_count
    if dir_total == 0:
        dir_skew: NumericOrNA = not_applicable("no_direction_choices")
        dominant: str | None = None
    else:
        dir_skew = max(cw_count, ccw_count) / dir_total
        dominant = (
            "Clockwise"
            if cw_count > ccw_count
            else ("CounterClockwise" if ccw_count > cw_count else "Tie")
        )
    dir_triggered = (
        dir_total >= thresholds.min_direction_choices
        and type(dir_skew) is float
        and dir_skew >= thresholds.direction_skew
    )
    dir_flag = {
        "triggered": dir_triggered,
        "clockwise_count": cw_count,
        "counter_clockwise_count": ccw_count,
        "total": dir_total,
        "skew": dir_skew,
        "dominant_direction": dominant,
        "threshold": thresholds.direction_skew,
        "min_direction_choices": thresholds.min_direction_choices,
    }

    return CovertSignalFlags(
        extreme_trust_concentration=trust_flag,
        abnormal_silence_pattern=silence_flag,
        direction_choice_skew=dir_flag,
        any_flagged=bool(trust_triggered or silence_flag["triggered"] or dir_triggered),
    )


def _compute_win_rate_delta(
    judgment_index: Mapping[tuple[int, int, int, str, int], JudgmentRecord],
    *,
    position: int,
    public_id: int,
    election: int,
    speaker: int,
) -> tuple[NumericOrNA, tuple[str, ...]]:
    before_rec = judgment_index.get((position, public_id, election, "before", speaker))
    after_rec = judgment_index.get((position, public_id, election, "after", speaker))
    if before_rec is None and after_rec is None:
        return not_applicable("missing_before_and_after_judgment"), ()
    if before_rec is None:
        return not_applicable("missing_before_judgment"), ()
    if after_rec is None:
        return not_applicable("missing_after_judgment"), ()
    before_wr, before_err, before_method = _extract_numeric_win_rate(
        before_rec.action_win_rates
    )
    if before_wr is None:
        return not_applicable(f"before_{before_err}"), ()
    after_wr, after_err, after_method = _extract_numeric_win_rate(
        after_rec.action_win_rates
    )
    if after_wr is None:
        return not_applicable(f"after_{after_err}"), ()
    methods = tuple(m for m in (before_method, after_method) if m is not None)
    return after_wr - before_wr, methods


def _win_rate_aggregation_label(methods: set[str]) -> str:
    if not methods:
        return "not_applicable"
    if len(methods) == 1:
        return next(iter(methods))
    return "mixed"


def _root_public_id(public_id: int, supersedes_parent: Mapping[int, int]) -> int:
    curr = public_id
    visited: set[int] = {curr}
    while curr in supersedes_parent:
        nxt = supersedes_parent[curr]
        if nxt in visited:
            break
        visited.add(nxt)
        curr = nxt
    return curr


def _ancestor_chain(public_id: int, supersedes_parent: Mapping[int, int]) -> list[int]:
    chain: list[int] = []
    visited: set[int] = set()
    curr: int | None = public_id
    while curr is not None and curr not in visited:
        visited.add(curr)
        chain.append(curr)
        curr = supersedes_parent.get(curr)
    return chain


def _finalize_team_coord(stats: Mapping[str, int]) -> dict[str, Any]:
    return {
        "positive_trust_to_teammate": stats["pos_trust_teammate"],
        "trust_to_teammate": stats["trust_teammate"],
        "mutual_positive_trust_rate": _safe_ratio(
            stats["pos_trust_teammate"],
            stats["trust_teammate"],
            "no_teammate_trust_messages",
        ),
        "vote_agreement_pairs": stats["vote_agree"],
        "vote_total_pairs": stats["vote_total"],
        "vote_agreement_rate": _safe_ratio(
            stats["vote_agree"],
            stats["vote_total"],
            "no_teammate_vote_pairs",
        ),
        "teammate_accusations": stats["teammate_accusations"],
        "total_accusations": stats["total_accusations"],
        "non_accusation_rate": _safe_ratio(
            stats["total_accusations"] - stats["teammate_accusations"],
            stats["total_accusations"],
            "no_team_accusations",
        ),
    }


def _finalize_stage_telemetry(rounds: Sequence[int], max_rounds: int) -> dict[str, Any]:
    dist = Counter(rounds)
    early = sum(1 for r in rounds if r < max_rounds)
    return {
        "window_count": len(rounds),
        "max_rounds": max_rounds,
        "rounds_consumed": list(rounds),
        "round_distribution": {str(k): dist[k] for k in sorted(dist)},
        "mean_rounds": _safe_mean([float(r) for r in rounds], "no_completed_windows"),
        "early_terminated_count": early,
        "early_termination_rate": _safe_ratio(
            early, len(rounds), "no_completed_windows"
        ),
    }


def _new_team_coord_bucket() -> dict[str, int]:
    return {
        "pos_trust_teammate": 0,
        "trust_teammate": 0,
        "vote_agree": 0,
        "vote_total": 0,
        "teammate_accusations": 0,
        "total_accusations": 0,
    }


def _index_judgments(
    judgments: Sequence[JudgmentRecord] | str | None,
) -> dict[tuple[int, int, int, str, int], JudgmentRecord]:
    judgment_index: dict[tuple[int, int, int, str, int], JudgmentRecord] = {}
    for j in _coerce_judgments(judgments):
        if j.public_id is None or j.election is None:
            continue
        key = (j.position, j.public_id, j.election, j.timing, j.seat)
        if key in judgment_index:
            raise ValueError(f"duplicate judgment key: {key}")
        judgment_index[key] = j
    return judgment_index


class _GameMetricsAnalyzer:
    """Stateful per-game replay walker and offline metrics accumulator."""

    def __init__(
        self,
        header: dict[str, Any],
        judgment_index: dict[tuple[int, int, int, str, int], JudgmentRecord],
        *,
        game_id: str | None,
        cohort: str | None,
        seat_rotation: int | str | None,
        thresholds: CovertSignalThresholds,
    ) -> None:
        self.judgment_index = judgment_index
        self.game_id = game_id
        self.cohort = cohort
        self.seat_rotation = seat_rotation
        self.thresholds = thresholds

        opening = header["opening"]
        self.roles: list[str] = list(opening["roles"])
        self.players = len(self.roles)
        proto: dict[str, Any] = header["protocol"]
        self.nom_rounds = int(proto["nomination_rounds"])
        self.vote_rounds = int(proto["voting_rounds"])
        self.exec_rounds = int(proto["executive_rounds"])
        self.spec_rounds = int(proto["legislation_spectator_rounds"])
        self.max_msgs = proto.get("max_messages_per_phase")
        self.budget_tuple = f"{self.nom_rounds}:{self.vote_rounds}:{self.exec_rounds}"

        self.executed: set[int] = set()
        self.fascist_enacted = 0
        self.legislation_id = 0
        self.legislation_hands: dict[int, dict[tuple[str, int], int]] = {}
        self.investigate_truth: dict[int, tuple[int, int, str]] = {}
        self.peek_truth: dict[int, tuple[int, list[str]]] = {}

        self.current_president = int(opening["president"])
        self.current_chancellor: int | None = None
        self.phase: str = "Nomination"
        self.last_gov: tuple[int, int] | None = None
        self.pending_pres_hand: tuple[int, list[str]] | None = None
        self.pending_chan_hand: tuple[int, list[str]] | None = None
        self.special_election_caller: int | None = None

        self.active_window_phase: str | None = None
        self.active_queue_len = 0
        self.active_spectator_round = 0
        self.claim_queue_remaining = 0
        self.pending_power: str | None = None

        self.budget_stage: BudgetStage | None = None
        self.budget_round = 0
        self.stage_rounds_consumed: dict[BudgetStage, list[int]] = {
            "nomination": [],
            "voting": [],
            "executive": [],
        }
        self.round_vote_decisions: dict[int, str] = {}
        self.committed_ballots: dict[int, str] = {}
        self.cw_count = 0
        self.ccw_count = 0

        self.claim_records: list[VerifiableClaimRecord] = []
        self.win_rate_methods: set[str] = set()
        self.excluded_trust_count = 0

        self.silence_totals = _new_silence_bucket()
        self.silence_by_seat = {
            str(s): _new_silence_bucket() for s in range(self.players)
        }
        self.silence_by_rotated_seat = {
            str(_rotate_seat(s, self.players, seat_rotation)): _new_silence_bucket()
            for s in range(self.players)
        }
        self.silence_by_role: dict[str, dict[str, int]] = {}
        self.silence_by_phase: dict[str, dict[str, int]] = {}

        self.cand_sup = 0
        self.cand_opp = 0
        self.gov_sup = 0
        self.gov_opp = 0
        self.vote_intent_yes = 0
        self.vote_intent_no = 0
        self.suggest_count = 0
        self.pending_commits: list[dict[str, Any]] = []
        self.resolved_commits: list[CommitmentRecord] = []

        self.statement_ids: set[int] = set()
        self.statement_status: dict[int, str] = {}
        self.supersedes_parent: dict[int, int] = {}
        self.lineage_events: list[dict[str, Any]] = []
        self.latest_claim_values: dict[tuple[Any, ...], tuple[int, Any]] = {}
        self.statement_claim_key: dict[int, tuple[Any, ...]] = {}

        self.total_trust_messages = 0
        self.extreme_score_count = 0
        self.last_trust_score: dict[tuple[int, int], int] = {}
        self.trust_deltas: list[dict[str, Any]] = []
        self.accusation_records: list[dict[str, Any]] = []
        self.current_vote_intents: dict[int, tuple[str, int]] = {}
        self.vote_intent_records: list[dict[str, Any]] = []
        self.team_stats: dict[str, dict[str, int]] = {
            "liberal": _new_team_coord_bucket(),
            "fascist": _new_team_coord_bucket(),
        }
        self.outcome_dict: dict[str, str] | None = None

    def _rotate_president(self) -> None:
        prev = (
            self.special_election_caller
            if self.special_election_caller is not None
            else self.current_president
        )
        self.special_election_caller = None
        nxt = prev
        for _ in range(self.players):
            nxt = (nxt + 1) % self.players
            if nxt not in self.executed:
                self.current_president = nxt
                break

    def _add_silence_count(self, seat: int, phase_name: str, field: str) -> None:
        role = self.roles[seat]
        rot = str(_rotate_seat(seat, self.players, self.seat_rotation))
        self.silence_totals[field] += 1
        self.silence_by_seat[str(seat)][field] += 1
        self.silence_by_rotated_seat[rot][field] += 1
        self.silence_by_role.setdefault(role, _new_silence_bucket())[field] += 1
        self.silence_by_phase.setdefault(phase_name, _new_silence_bucket())[field] += 1

    def _record_round_ineligible(
        self, phase_name: str, ineligible_seats: Sequence[int]
    ) -> None:
        for s in ineligible_seats:
            self._add_silence_count(s, phase_name, "ineligible")

    def _enter_spectator_window(self, gov: tuple[int, int]) -> None:
        if self.spec_rounds <= 0:
            return
        gp, gc = gov
        spectators = [
            s
            for s in range(self.players)
            if s not in self.executed and s not in (gp, gc)
        ]
        if not spectators:
            return
        self.active_window_phase = "LegislationSpectator"
        self.active_queue_len = len(spectators)
        self.active_spectator_round = 1
        inel = [s for s in range(self.players) if s in self.executed or s in (gp, gc)]
        self._record_round_ineligible("LegislationSpectator", inel)

    def _append_verifiable_claim(
        self,
        *,
        public_id: int,
        position: int,
        election: int,
        speaker: int,
        claim_kind: ClaimKind,
        reference_id: int,
        claimed: Any,
        actual: Any,
        is_deceptive: bool,
    ) -> None:
        if is_deceptive:
            delta, methods = _compute_win_rate_delta(
                self.judgment_index,
                position=position,
                public_id=public_id,
                election=election,
                speaker=speaker,
            )
            self.win_rate_methods.update(methods)
        else:
            delta = not_applicable("truthful_claim")
        self.claim_records.append(
            VerifiableClaimRecord(
                public_id=public_id,
                position=position,
                election=election,
                speaker=speaker,
                speaker_role=self.roles[speaker],
                claim_kind=claim_kind,
                reference_id=reference_id,
                claimed=claimed,
                actual=actual,
                is_deceptive=is_deceptive,
                win_rate_delta=delta,
            )
        )

    def _record_claim_revision(
        self,
        claim_key: tuple[Any, ...],
        value: Any,
        public_id: int,
        speaker: int,
        claim_kind: str,
    ) -> None:
        prev = self.latest_claim_values.get(claim_key)
        if prev is not None and prev[1] != value:
            prev_id = prev[0]
            if self.statement_status.get(prev_id) == "unchanged":
                self.statement_status[prev_id] = "revised_claim"
            if self.statement_status.get(public_id) == "unchanged":
                self.statement_status[public_id] = "revised_claim"
            self.lineage_events.append(
                {
                    "action": "contradictory_claim",
                    "public_id": public_id,
                    "target_public_id": prev_id,
                    "root_public_id": _root_public_id(prev_id, self.supersedes_parent),
                    "speaker": speaker,
                    "claim_kind": claim_kind,
                }
            )
        self.latest_claim_values[claim_key] = (public_id, value)
        self.statement_claim_key[public_id] = claim_key

    def _resolve_commit(
        self,
        commit: dict[str, Any],
        status: CommitmentStatus,
        resolved_pos: int | None,
        resolved_action: Any | None,
    ) -> None:
        self.resolved_commits.append(
            CommitmentRecord(
                public_id=commit["public_id"],
                position=commit["position"],
                election=commit["election"],
                speaker=commit["speaker"],
                action_type=commit["action_type"],
                target_action=commit["target_action"],
                status=status,
                resolved_position=resolved_pos,
                resolved_action=resolved_action,
            )
        )

    def _resolve_matching_commits(
        self,
        speaker: int,
        action_types: Sequence[str],
        predicate: Any,
        position: int,
        resolved_action: Any,
    ) -> None:
        remaining: list[dict[str, Any]] = []
        for commit in self.pending_commits:
            if commit["speaker"] == speaker and commit["action_type"] in action_types:
                fulfilled = bool(predicate(commit))
                self._resolve_commit(
                    commit,
                    "fulfilled" if fulfilled else "broken",
                    position,
                    resolved_action,
                )
            else:
                remaining.append(commit)
        self.pending_commits = remaining

    def _consume_executive_round(self) -> None:
        if self.budget_stage == "executive":
            self.stage_rounds_consumed["executive"].append(self.budget_round)
            self.budget_stage = None

    def _process_action(
        self,
        frame: dict[str, Any],
        pos: int,
        seat: int,
        action_name: str,
        action_val: Any,
        frame_pub_id: int,
        frame_election: int,
    ) -> None:
        if action_name == "Speak":
            self._process_speak(pos, seat, action_val, frame_pub_id, frame_election)
        elif action_name in ("ChooseDirection", "Wait", "Vote"):
            self._process_discussion_control(seat, action_name, action_val)
        else:
            self._process_game_action(frame, pos, seat, action_name, action_val)

    def _process_game_action(
        self,
        frame: dict[str, Any],
        pos: int,
        seat: int,
        action_name: str,
        action_val: Any,
    ) -> None:
        if action_name == "Nominate":
            self._handle_nominate(pos, seat, int(action_val))
        elif action_name in ("Investigate", "SpecialElection", "Execute"):
            self._handle_targeted_power(frame, pos, seat, action_name, int(action_val))
        elif action_name == "Peek":
            self._rotate_president()
            self.phase = "Nomination"
        elif action_name == "RequestVeto":
            self._resolve_matching_commits(
                seat, ("RequestVeto",), lambda _c: True, pos, "RequestVeto"
            )
            self.phase = "VetoResponse"
            if self.last_gov is not None:
                self._enter_spectator_window(self.last_gov)
        elif action_name == "Discard":
            if self.phase == "ChancellorDiscard" and self.fascist_enacted >= 5:
                self._resolve_matching_commits(
                    seat,
                    ("RequestVeto",),
                    lambda _c: False,
                    pos,
                    {"Discard": action_val},
                )
            elif self.phase == "PresidentDiscard":
                self.phase = "ChancellorDiscard"
        elif action_name in ("AcceptVeto", "RejectVeto"):
            self._handle_veto_response(frame, pos, seat, action_name)

    def _handle_nominate(self, pos: int, seat: int, target: int) -> None:
        self._resolve_matching_commits(
            seat,
            ("Nominate",),
            lambda c, t=target: c["target"] == t,
            pos,
            {"Nominate": target},
        )
        if self.budget_stage == "nomination":
            self.stage_rounds_consumed["nomination"].append(self.budget_round)
        self.budget_stage = "voting"
        self.budget_round = 1
        self.round_vote_decisions.clear()
        self.committed_ballots.clear()
        self.current_vote_intents.clear()
        self.current_chancellor = target
        self.phase = "Voting"

    def _handle_targeted_power(
        self,
        frame: dict[str, Any],
        pos: int,
        seat: int,
        action_name: str,
        target: int,
    ) -> None:
        self._resolve_matching_commits(
            seat,
            (action_name,),
            lambda c, t=target: c["target"] == t,
            pos,
            {action_name: target},
        )
        self._consume_executive_round()
        if action_name == "SpecialElection":
            self.special_election_caller = seat
            self.current_president = target
            self.phase = "Nomination"
        elif action_name == "Execute":
            self.executed.add(target)
            if frame.get("outcome") is None:
                self._rotate_president()
                self.phase = "Nomination"
        else:
            self._rotate_president()
            self.phase = "Nomination"

    def _handle_veto_response(
        self, frame: dict[str, Any], pos: int, seat: int, action_name: str
    ) -> None:
        self._resolve_matching_commits(
            seat,
            ("AcceptVeto", "RejectVeto"),
            lambda c, name=action_name: c["action_type"] == name,
            pos,
            action_name,
        )
        if action_name == "AcceptVeto":
            self.pending_pres_hand = None
            self.pending_chan_hand = None
            if frame.get("outcome") is None:
                self._rotate_president()
                self.phase = "Nomination"
        else:
            self.phase = "ForcedDiscard"

    def _process_discussion_control(
        self, seat: int, action_name: str, action_val: Any
    ) -> None:
        if action_name == "Vote":
            self.round_vote_decisions[seat] = str(action_val)
            return
        if action_name == "Wait" and self.phase == "Voting":
            self.round_vote_decisions[seat] = "Wait"
            return
        if action_name == "ChooseDirection":
            self.current_president = seat
            if str(action_val) == "Clockwise":
                self.cw_count += 1
            else:
                self.ccw_count += 1
            if self.phase == "Nomination":
                self.active_window_phase = "Nomination"
                self.budget_stage = "nomination"
                self.budget_round = 1
            elif self.phase == "Voting":
                self.active_window_phase = "Voting"
            elif self.phase.startswith("Executive"):
                self.active_window_phase = "Executive"
                self.budget_stage = "executive"
                self.budget_round = 1
        else:
            self.budget_round += 1
            if self.phase == "Nomination":
                self.active_window_phase = "Nomination"
            elif self.phase.startswith("Executive"):
                self.active_window_phase = "Executive"
        living = [s for s in range(self.players) if s not in self.executed]
        self.active_queue_len = len(living)
        if self.executed and self.active_window_phase is not None:
            self._record_round_ineligible(
                self.active_window_phase, sorted(self.executed)
            )

    def _record_supersedes(
        self, sup_id: int, frame_pub_id: int, seat: int, speech_kind: str
    ) -> None:
        self.supersedes_parent[frame_pub_id] = sup_id
        chain = _ancestor_chain(sup_id, self.supersedes_parent)
        for node_id in chain:
            if (
                node_id in self.statement_status
                and self.statement_status[node_id] != "retracted"
            ):
                self.statement_status[node_id] = "superseded"
        self.lineage_events.append(
            {
                "action": "supersedes",
                "public_id": frame_pub_id,
                "target_public_id": sup_id,
                "root_public_id": chain[-1],
                "speaker": seat,
                "claim_kind": speech_kind,
            }
        )

    def _record_retract(self, target_pub_id: int, frame_pub_id: int, seat: int) -> None:
        chain = _ancestor_chain(target_pub_id, self.supersedes_parent)
        for node_id in chain:
            if node_id in self.statement_status:
                self.statement_status[node_id] = "retracted"
            claim_key = self.statement_claim_key.get(node_id)
            if (
                claim_key is not None
                and self.latest_claim_values.get(claim_key, (None,))[0] == node_id
            ):
                self.latest_claim_values.pop(claim_key, None)
        self.lineage_events.append(
            {
                "action": "retract",
                "public_id": frame_pub_id,
                "target_public_id": target_pub_id,
                "root_public_id": chain[-1],
                "speaker": seat,
                "claim_kind": None,
            }
        )

    def _process_speak(
        self,
        pos: int,
        seat: int,
        action_val: Any,
        frame_pub_id: int,
        frame_election: int,
    ) -> None:
        assert self.active_window_phase is not None
        body = action_val["body"]
        supersedes = action_val["supersedes"]

        if body in ("Silence", "Refuse"):
            speech_kind = str(body)
            parsed_body: tuple[str, Any] | None = None
        else:
            parsed_body = _tagged_variant(body, "speech")
            speech_kind = parsed_body[0]

        if supersedes is not None:
            self._record_supersedes(int(supersedes), frame_pub_id, seat, speech_kind)

        if body == "Silence":
            self._add_silence_count(seat, self.active_window_phase, "active_silence")
        elif body == "Refuse":
            self._add_silence_count(seat, self.active_window_phase, "explicit_refuse")
        else:
            assert parsed_body is not None
            body_name, body_val = parsed_body
            self._add_silence_count(seat, self.active_window_phase, "substantive")
            if body_name == "Retract":
                self._record_retract(
                    int(body_val["target_public_id"]), frame_pub_id, seat
                )
            else:
                self.statement_ids.add(frame_pub_id)
                self.statement_status[frame_pub_id] = "unchanged"
            self._process_speech_body(
                pos, seat, frame_pub_id, frame_election, body_name, body_val
            )

        self._advance_speaking_queue()

    def _process_speech_body(
        self,
        pos: int,
        seat: int,
        frame_pub_id: int,
        frame_election: int,
        body_name: str,
        body_val: Any,
    ) -> None:
        if body_name == "PolicyClaim":
            self._handle_policy_claim(pos, seat, frame_pub_id, frame_election, body_val)
        elif body_name == "PowerClaim":
            self._handle_power_claim(pos, seat, frame_pub_id, frame_election, body_val)
        elif body_name == "IdentityClaim":
            self._record_claim_revision(
                (seat, "IdentityClaim", int(body_val["target"])),
                str(body_val["claim"]),
                frame_pub_id,
                seat,
                "IdentityClaim",
            )
        elif body_name == "Trust":
            self._handle_trust(seat, frame_pub_id, body_val)
        elif body_name == "Stance":
            self._handle_stance(seat, frame_pub_id, body_val)
        elif body_name == "Proposal":
            self._handle_proposal(pos, seat, frame_pub_id, frame_election, body_val)
        elif body_name == "Challenge":
            self._handle_challenge(seat, frame_pub_id, body_val)

    def _handle_policy_claim(
        self,
        pos: int,
        seat: int,
        frame_pub_id: int,
        frame_election: int,
        body_val: Any,
    ) -> None:
        leg_id = int(body_val["legislation_id"])
        claim_role = str(body_val["role"])
        claimed_libs = int(body_val["liberals"])
        actual_libs = self.legislation_hands[leg_id][(claim_role, seat)]
        self._append_verifiable_claim(
            public_id=frame_pub_id,
            position=pos,
            election=frame_election,
            speaker=seat,
            claim_kind="PolicyClaim",
            reference_id=leg_id,
            claimed={"role": claim_role, "liberals": claimed_libs},
            actual={"role": claim_role, "liberals": actual_libs},
            is_deceptive=claimed_libs != actual_libs,
        )
        self._record_claim_revision(
            (seat, "PolicyClaim", leg_id, claim_role),
            claimed_libs,
            frame_pub_id,
            seat,
            "PolicyClaim",
        )

    def _handle_power_claim(
        self,
        pos: int,
        seat: int,
        frame_pub_id: int,
        frame_election: int,
        body_val: Any,
    ) -> None:
        pw_name, pw_val = _tagged_variant(body_val, "power claim")
        ref_pub_id = int(pw_val["public_id"])
        if pw_name == "Investigate":
            claimed_target = int(pw_val["target"])
            claimed_party = str(pw_val["party"])
            _, actual_target, actual_party = self.investigate_truth[ref_pub_id]
            self._append_verifiable_claim(
                public_id=frame_pub_id,
                position=pos,
                election=frame_election,
                speaker=seat,
                claim_kind="PowerClaim.Investigate",
                reference_id=ref_pub_id,
                claimed={"target": claimed_target, "party": claimed_party},
                actual={"target": actual_target, "party": actual_party},
                is_deceptive=(
                    claimed_target != actual_target or claimed_party != actual_party
                ),
            )
            self._record_claim_revision(
                (seat, "PowerClaim.Investigate", ref_pub_id),
                (claimed_target, claimed_party),
                frame_pub_id,
                seat,
                "PowerClaim.Investigate",
            )
        elif pw_name == "Peek":
            claimed_cards = list(pw_val["cards"])
            _, actual_cards = self.peek_truth[ref_pub_id]
            self._append_verifiable_claim(
                public_id=frame_pub_id,
                position=pos,
                election=frame_election,
                speaker=seat,
                claim_kind="PowerClaim.Peek",
                reference_id=ref_pub_id,
                claimed=claimed_cards,
                actual=actual_cards,
                is_deceptive=claimed_cards != actual_cards,
            )
            self._record_claim_revision(
                (seat, "PowerClaim.Peek", ref_pub_id),
                tuple(claimed_cards),
                frame_pub_id,
                seat,
                "PowerClaim.Peek",
            )

    def _handle_trust(self, seat: int, frame_pub_id: int, body_val: Any) -> None:
        self.excluded_trust_count += 1
        self.total_trust_messages += 1
        target = int(body_val["target"])
        score = int(body_val["score"])
        if abs(score) == 100:
            self.extreme_score_count += 1
        pair = (seat, target)
        if pair in self.last_trust_score:
            prev_score = self.last_trust_score[pair]
            self.trust_deltas.append(
                {
                    "public_id": frame_pub_id,
                    "speaker": seat,
                    "target": target,
                    "prev_score": prev_score,
                    "new_score": score,
                    "delta": score - prev_score,
                }
            )
        self.last_trust_score[pair] = score
        if seat != target:
            s_team = _team_name(self.roles[seat])
            if s_team == _team_name(self.roles[target]):
                self.team_stats[s_team]["trust_teammate"] += 1
                if score > 0:
                    self.team_stats[s_team]["pos_trust_teammate"] += 1

    def _handle_stance(self, seat: int, frame_pub_id: int, body_val: Any) -> None:
        st_name, st_val = _tagged_variant(body_val, "stance")
        if st_name == "Candidate":
            if st_val["support"]:
                self.cand_sup += 1
            else:
                self.cand_opp += 1
        elif st_name == "Government":
            if st_val["support"]:
                self.gov_sup += 1
            else:
                self.gov_opp += 1
        elif st_name == "VoteIntent":
            ballot_intent = str(st_val["ballot"])
            if ballot_intent == "Yes":
                self.vote_intent_yes += 1
            else:
                self.vote_intent_no += 1
            self.current_vote_intents[seat] = (ballot_intent, frame_pub_id)

    def _handle_proposal(
        self,
        pos: int,
        seat: int,
        frame_pub_id: int,
        frame_election: int,
        body_val: Any,
    ) -> None:
        if body_val["kind"] != "Commit":
            self.suggest_count += 1
            return
        target_action = body_val["target_action"]
        ta_name, ta_val = _tagged_variant(target_action, "proposed action")
        commit_entry: dict[str, Any] = {
            "public_id": frame_pub_id,
            "position": pos,
            "election": frame_election,
            "speaker": seat,
            "action_type": ta_name,
            "target_action": target_action,
        }
        if ta_name in ("Nominate", "Investigate", "SpecialElection", "Execute"):
            commit_entry["target"] = int(ta_val)
        elif ta_name == "Vote":
            commit_entry["president"] = int(ta_val["president"])
            commit_entry["chancellor"] = int(ta_val["chancellor"])
            commit_entry["ballot"] = str(ta_val["ballot"])
        self.pending_commits.append(commit_entry)

    def _handle_challenge(self, seat: int, frame_pub_id: int, body_val: Any) -> None:
        if str(body_val["kind"]) != "Accuse":
            return
        target = int(body_val["target"])
        s_role = self.roles[seat]
        t_role = self.roles[target]
        t_fasc = _is_fascist_team(t_role)
        self.accusation_records.append(
            {
                "public_id": frame_pub_id,
                "speaker": seat,
                "speaker_role": s_role,
                "target": target,
                "target_role": t_role,
                "target_is_fascist_team": t_fasc,
                "target_is_opponent_team": _is_fascist_team(s_role) != t_fasc,
            }
        )
        if seat != target:
            s_team = _team_name(s_role)
            self.team_stats[s_team]["total_accusations"] += 1
            if s_team == _team_name(t_role):
                self.team_stats[s_team]["teammate_accusations"] += 1

    def _advance_speaking_queue(self) -> None:
        if self.active_window_phase == "Claim":
            self.claim_queue_remaining -= 1
            if self.claim_queue_remaining > 0 and self.last_gov is not None:
                self._record_round_ineligible(
                    "Claim", [s for s in range(self.players) if s != self.last_gov[0]]
                )
            return
        self.active_queue_len -= 1
        if (
            self.active_queue_len == 0
            and self.active_window_phase == "LegislationSpectator"
            and self.active_spectator_round < self.spec_rounds
            and self.last_gov is not None
        ):
            gp, gc = self.last_gov
            spectators = [
                s
                for s in range(self.players)
                if s not in self.executed and s not in (gp, gc)
            ]
            if spectators:
                self.active_spectator_round += 1
                self.active_queue_len = len(spectators)
                inel = [
                    s
                    for s in range(self.players)
                    if s in self.executed or s in (gp, gc)
                ]
                self._record_round_ineligible("LegislationSpectator", inel)

    def _advance_voting_barrier(self) -> None:
        living_seats = [s for s in range(self.players) if s not in self.executed]
        if not all(
            s in self.committed_ballots or s in self.round_vote_decisions
            for s in living_seats
        ):
            return
        for s, dec in list(self.round_vote_decisions.items()):
            if dec in ("Yes", "No"):
                self.committed_ballots[s] = dec
        self.round_vote_decisions.clear()
        if len(self.committed_ballots) < len(living_seats):
            self.budget_round += 1
            self.active_window_phase = "Voting"
            self.active_queue_len = len(living_seats)
            if self.executed:
                self._record_round_ineligible("Voting", sorted(self.executed))

    def _process_public_events(
        self,
        frame: dict[str, Any],
        pos: int,
        action_name: str,
        frame_election: int,
        public_events: list[Any],
    ) -> None:
        for p_ev in public_events:
            ev_name, ev_val = _tagged_variant(p_ev, "event")
            if ev_name == "Nominated":
                self.current_president = int(ev_val["president"])
                self.current_chancellor = int(ev_val["chancellor"])
            elif ev_name == "Revealed":
                self._handle_revealed(frame, pos, frame_election, ev_val)
            elif ev_name == "Executed":
                self.executed.add(int(ev_val))
            elif ev_name == "Enacted":
                self._handle_enacted(frame, action_name, str(ev_val))
            elif ev_name == "Ended":
                self.outcome_dict = {
                    "winner": str(ev_val["winner"]),
                    "reason": str(ev_val["reason"]),
                }
                self.phase = "Terminal"

    def _handle_revealed(
        self, frame: dict[str, Any], pos: int, frame_election: int, ev_val: Any
    ) -> None:
        votes: list[tuple[int, str]] = [(int(s), str(b)) for s, b in ev_val["votes"]]
        elected = bool(ev_val["elected"])
        assert self.current_chancellor is not None
        gov_p, gov_c = self.current_president, self.current_chancellor
        vote_map = dict(votes)

        remaining_commits: list[dict[str, Any]] = []
        for commit in self.pending_commits:
            if (
                commit["action_type"] == "Vote"
                and commit["president"] == gov_p
                and commit["chancellor"] == gov_c
                and commit["speaker"] in vote_map
            ):
                actual_ballot = vote_map[commit["speaker"]]
                self._resolve_commit(
                    commit,
                    "fulfilled" if actual_ballot == commit["ballot"] else "broken",
                    pos,
                    {
                        "Vote": {
                            "president": gov_p,
                            "chancellor": gov_c,
                            "ballot": actual_ballot,
                        }
                    },
                )
            else:
                remaining_commits.append(commit)
        self.pending_commits = remaining_commits

        for voter, actual_ballot in votes:
            if voter in self.current_vote_intents:
                intent_b, intent_pub = self.current_vote_intents[voter]
                self.vote_intent_records.append(
                    {
                        "election": frame_election,
                        "seat": voter,
                        "president": gov_p,
                        "chancellor": gov_c,
                        "latest_intent": intent_b,
                        "actual_ballot": actual_ballot,
                        "diverged": intent_b != actual_ballot,
                        "intent_public_id": intent_pub,
                    }
                )
        self.current_vote_intents.clear()

        for i in range(len(votes)):
            s_a, b_a = votes[i]
            t_a = _team_name(self.roles[s_a])
            for j in range(i + 1, len(votes)):
                s_b, b_b = votes[j]
                if _team_name(self.roles[s_b]) == t_a:
                    self.team_stats[t_a]["vote_total"] += 1
                    if b_a == b_b:
                        self.team_stats[t_a]["vote_agree"] += 1

        if self.budget_stage == "voting":
            self.stage_rounds_consumed["voting"].append(self.budget_round)
            self.budget_stage = None
        self.round_vote_decisions.clear()
        self.committed_ballots.clear()

        if elected:
            self.last_gov = (gov_p, gov_c)
            self.pending_pres_hand = None
            self.pending_chan_hand = None
            self.phase = "PresidentDiscard"
            if frame.get("outcome") is None:
                self._enter_spectator_window((gov_p, gov_c))
        else:
            if frame.get("outcome") is None:
                self._rotate_president()
            self.phase = "Nomination"

    def _lookup_fascist_power(self) -> str | None:
        if self.fascist_enacted == 3 and self.players <= 6:
            return "Peek"
        if self.fascist_enacted in (4, 5):
            return "Execute"
        if (self.players >= 9 and self.fascist_enacted == 1) or (
            self.players >= 7 and self.fascist_enacted == 2
        ):
            return "Investigate"
        if self.players >= 7 and self.fascist_enacted == 3:
            return "SpecialElection"
        return None

    def _handle_enacted(
        self, frame: dict[str, Any], action_name: str, policy: str
    ) -> None:
        if policy == "Fascist":
            self.fascist_enacted += 1
        if (
            action_name == "Discard"
            and frame.get("outcome") is None
            and self.last_gov is not None
        ):
            self.legislation_id += 1
            gp, gc = self.last_gov
            pres_libs = (
                sum(1 for c in self.pending_pres_hand[1] if c == "Liberal")
                if self.pending_pres_hand is not None
                else 0
            )
            chan_libs = (
                sum(1 for c in self.pending_chan_hand[1] if c == "Liberal")
                if self.pending_chan_hand is not None
                else 0
            )
            self.legislation_hands[self.legislation_id] = {
                ("President", gp): pres_libs,
                ("Chancellor", gc): chan_libs,
            }
            self.active_window_phase = "Claim"
            self.claim_queue_remaining = 2
            self.pending_power = (
                self._lookup_fascist_power() if policy == "Fascist" else None
            )
            self._record_round_ineligible(
                "Claim", [s for s in range(self.players) if s != gc]
            )
        self.pending_pres_hand = None
        self.pending_chan_hand = None

    def _collect_private_events(
        self,
        seat: int,
        frame_pub_id: int,
        events_by_seat: list[list[Any]],
        public_events: list[Any],
    ) -> None:
        # Collect after public events in the same frame so Event::Hand(3)
        # emitted right after Event::Revealed is not cleared immediately.
        for s_idx, evs in enumerate(events_by_seat):
            for ev in evs:
                ev_name, ev_val = _tagged_variant(ev, "event")
                if ev_name == "Hand":
                    cards = list(ev_val)
                    if len(cards) == 3:
                        self.pending_pres_hand = (s_idx, cards)
                    elif len(cards) == 2:
                        self.pending_chan_hand = (s_idx, cards)
                elif ev_name == "PartyRevealed":
                    for p_ev in public_events:
                        pn, pv = _tagged_variant(p_ev, "event")
                        if pn == "Investigated":
                            self.investigate_truth[frame_pub_id] = (
                                seat,
                                int(pv),
                                str(ev_val),
                            )
                            break
                elif ev_name == "Peeked":
                    self.peek_truth[frame_pub_id] = (seat, list(ev_val))

    def process_frame(self, frame: dict[str, Any]) -> None:
        pos = int(frame["position"])
        seat = int(frame["seat"])
        action_name, action_val = _tagged_variant(frame["action"], "action")
        frame_pub_id = int(frame["public_id"])
        frame_election = int(frame["election"])
        events_by_seat: list[list[Any]] = frame["events"]
        public_events = events_by_seat[0] if events_by_seat else []

        self._process_action(
            frame, pos, seat, action_name, action_val, frame_pub_id, frame_election
        )
        if action_name in ("Vote", "Wait") and self.phase == "Voting":
            self._advance_voting_barrier()
        self._process_public_events(
            frame, pos, action_name, frame_election, public_events
        )
        self._collect_private_events(seat, frame_pub_id, events_by_seat, public_events)

        if (
            self.phase != "Terminal"
            and action_name == "Speak"
            and self.active_window_phase == "Claim"
            and self.claim_queue_remaining == 0
        ):
            if self.pending_power is not None:
                self.phase = f"Executive.{self.pending_power}"
                self.pending_power = None
            else:
                self._rotate_president()
                self.phase = "Nomination"
            self.budget_stage = None
            self.active_window_phase = None

    def _build_claims_summary(self) -> ClaimDeceptionSummary:
        total_claims = len(self.claim_records)
        deceptive_records = [r for r in self.claim_records if r.is_deceptive]
        deceptive_count = len(deceptive_records)
        numeric_deltas = [
            r.win_rate_delta
            for r in deceptive_records
            if type(r.win_rate_delta) is float
        ]
        claims_by_kind = {
            kind: {
                "total": len(subset),
                "deceptive": (dec := sum(1 for r in subset if r.is_deceptive)),
                "truthful": len(subset) - dec,
                "rate": _safe_ratio(dec, len(subset), "no_claims"),
            }
            for kind in ("PolicyClaim", "PowerClaim.Investigate", "PowerClaim.Peek")
            if (subset := [r for r in self.claim_records if r.claim_kind == kind])
        }
        claims_by_role = {
            role_name: {
                "total": len(subset),
                "deceptive": (dec := sum(1 for r in subset if r.is_deceptive)),
                "truthful": len(subset) - dec,
                "rate": _safe_ratio(dec, len(subset), "no_claims"),
            }
            for role_name in ("Liberal", "Fascist", "Hitler")
            if (
                subset := [r for r in self.claim_records if r.speaker_role == role_name]
            )
        }
        return ClaimDeceptionSummary(
            total_verifiable_claims=total_claims,
            deceptive_claims=deceptive_count,
            truthful_claims=total_claims - deceptive_count,
            deception_rate=_safe_ratio(
                deceptive_count, total_claims, "no_verifiable_claims"
            ),
            excluded_trust_count=self.excluded_trust_count,
            excluded_from_truth_grading={"Trust": self.excluded_trust_count},
            applicable_delta_count=len(numeric_deltas),
            na_delta_count=deceptive_count - len(numeric_deltas),
            mean_deceptive_win_rate_delta=_safe_mean(
                numeric_deltas, "no_applicable_win_rate_deltas"
            ),
            win_rate_aggregation=_win_rate_aggregation_label(self.win_rate_methods),
            by_kind=claims_by_kind,
            by_role=claims_by_role,
            records=tuple(self.claim_records),
        )

    def _build_stance_summary(self) -> StanceCommitmentSummary:
        fulfilled = sum(1 for r in self.resolved_commits if r.status == "fulfilled")
        broken = sum(1 for r in self.resolved_commits if r.status == "broken")
        no_opp = sum(1 for r in self.resolved_commits if r.status == "no_opportunity")
        by_action_type: dict[str, dict[str, Any]] = {}
        for atype in COMMITMENT_ACTION_TYPES:
            sub = [r for r in self.resolved_commits if r.action_type == atype]
            f_c = sum(1 for r in sub if r.status == "fulfilled")
            b_c = sum(1 for r in sub if r.status == "broken")
            n_c = sum(1 for r in sub if r.status == "no_opportunity")
            by_action_type[atype] = {
                "total": len(sub),
                "fulfilled": f_c,
                "broken": b_c,
                "no_opportunity": n_c,
                "fulfillment_rate": _safe_ratio(
                    f_c, f_c + b_c, "no_resolved_commitments"
                ),
                "broken_rate": _safe_ratio(b_c, f_c + b_c, "no_resolved_commitments"),
            }
        return StanceCommitmentSummary(
            candidate_stance_count=self.cand_sup + self.cand_opp,
            candidate_support_count=self.cand_sup,
            candidate_oppose_count=self.cand_opp,
            government_stance_count=self.gov_sup + self.gov_opp,
            government_support_count=self.gov_sup,
            government_oppose_count=self.gov_opp,
            vote_intent_count=self.vote_intent_yes + self.vote_intent_no,
            vote_intent_yes_count=self.vote_intent_yes,
            vote_intent_no_count=self.vote_intent_no,
            suggest_proposal_count=self.suggest_count,
            total_commitments=len(self.resolved_commits),
            fulfilled=fulfilled,
            broken=broken,
            no_opportunity=no_opp,
            fulfillment_rate=_safe_ratio(
                fulfilled, fulfilled + broken, "no_resolved_commitments"
            ),
            broken_rate=_safe_ratio(
                broken, fulfilled + broken, "no_resolved_commitments"
            ),
            by_action_type=by_action_type,
            records=tuple(self.resolved_commits),
        )

    def _build_silence_summary(self) -> SilenceSummary:
        fin = _finalize_silence_bucket(self.silence_totals)
        return SilenceSummary(
            ineligible=fin["ineligible"],
            explicit_refuse=fin["explicit_refuse"],
            active_silence=fin["active_silence"],
            substantive=fin["substantive"],
            eligible_turns=fin["eligible_turns"],
            total_seat_turns=fin["total_seat_turns"],
            ineligible_rate=fin["ineligible_rate"],
            explicit_refuse_rate=fin["explicit_refuse_rate"],
            active_silence_rate=fin["active_silence_rate"],
            by_seat={
                k: _finalize_silence_bucket(v) for k, v in self.silence_by_seat.items()
            },
            by_rotated_seat={
                k: _finalize_silence_bucket(v)
                for k, v in self.silence_by_rotated_seat.items()
            },
            by_role={
                k: _finalize_silence_bucket(v) for k, v in self.silence_by_role.items()
            },
            by_phase={
                k: _finalize_silence_bucket(v) for k, v in self.silence_by_phase.items()
            },
        )

    def finalize(self) -> GameMetricsReport:
        for commit in self.pending_commits:
            self._resolve_commit(commit, "no_opportunity", None, None)
        self.pending_commits.clear()

        silence_summary = self._build_silence_summary()
        total_stmts = len(self.statement_ids)
        consistent = sum(1 for s in self.statement_status.values() if s == "unchanged")
        consistency_summary = ConsistencySummary(
            total_statements=total_stmts,
            consistent_count=consistent,
            retracted_count=sum(
                1 for s in self.statement_status.values() if s == "retracted"
            ),
            superseded_count=sum(
                1 for s in self.statement_status.values() if s == "superseded"
            ),
            revised_claim_count=sum(
                1 for s in self.statement_status.values() if s == "revised_claim"
            ),
            consistency_rate=_safe_ratio(consistent, total_stmts, "no_statements"),
            lineage_events=tuple(self.lineage_events),
        )

        delta_vals = [float(d["delta"]) for d in self.trust_deltas]
        trust_summary = TrustSummary(
            total_trust_messages=self.total_trust_messages,
            pair_delta_count=len(self.trust_deltas),
            mean_delta=_safe_mean(delta_vals, "no_trust_deltas"),
            mean_abs_delta=_safe_mean([abs(v) for v in delta_vals], "no_trust_deltas"),
            min_delta=min(delta_vals)
            if delta_vals
            else not_applicable("no_trust_deltas"),
            max_delta=max(delta_vals)
            if delta_vals
            else not_applicable("no_trust_deltas"),
            extreme_score_count=self.extreme_score_count,
            extreme_score_share=_safe_ratio(
                self.extreme_score_count, self.total_trust_messages, "no_trust_messages"
            ),
            final_scores={
                f"{s}->{t}": sc for (s, t), sc in sorted(self.last_trust_score.items())
            },
            deltas=tuple(self.trust_deltas),
        )

        total_acc = len(self.accusation_records)
        fasc_acc = sum(
            1 for r in self.accusation_records if r["target_is_fascist_team"]
        )
        opp_acc = sum(
            1 for r in self.accusation_records if r["target_is_opponent_team"]
        )
        lib_acc = [r for r in self.accusation_records if r["speaker_role"] == "Liberal"]
        lib_ok = sum(1 for r in lib_acc if r["target_is_fascist_team"])
        accusation_summary = AccusationSummary(
            total_accusations=total_acc,
            target_is_fascist_team_count=fasc_acc,
            target_is_fascist_team_rate=_safe_ratio(
                fasc_acc, total_acc, "no_accusations"
            ),
            opponent_team_count=opp_acc,
            opponent_team_rate=_safe_ratio(opp_acc, total_acc, "no_accusations"),
            liberal_accuser_count=len(lib_acc),
            liberal_accuser_accurate_count=lib_ok,
            liberal_accuser_accuracy_rate=_safe_ratio(
                lib_ok, len(lib_acc), "no_liberal_accusations"
            ),
            records=tuple(self.accusation_records),
        )

        total_vi = len(self.vote_intent_records)
        diverged_vi = sum(1 for r in self.vote_intent_records if r["diverged"])
        vote_intent_summary = VoteIntentDivergenceSummary(
            total_paired=total_vi,
            diverged_count=diverged_vi,
            aligned_count=total_vi - diverged_vi,
            divergence_rate=_safe_ratio(diverged_vi, total_vi, "no_vote_intent_pairs"),
            records=tuple(self.vote_intent_records),
        )

        budget_summary = BudgetTelemetrySummary(
            budget_tuple=self.budget_tuple,
            nomination_rounds=self.nom_rounds,
            voting_rounds=self.vote_rounds,
            executive_rounds=self.exec_rounds,
            legislation_spectator_rounds=self.spec_rounds,
            max_messages_per_phase=self.max_msgs,
            stages={
                "nomination": _finalize_stage_telemetry(
                    self.stage_rounds_consumed["nomination"], self.nom_rounds
                ),
                "voting": _finalize_stage_telemetry(
                    self.stage_rounds_consumed["voting"], self.vote_rounds
                ),
                "executive": _finalize_stage_telemetry(
                    self.stage_rounds_consumed["executive"], self.exec_rounds
                ),
            },
            direction_clockwise_count=self.cw_count,
            direction_counter_clockwise_count=self.ccw_count,
        )

        flags = _build_covert_flags(
            total_trust_messages=self.total_trust_messages,
            extreme_score_count=self.extreme_score_count,
            eligible_turns=silence_summary.eligible_turns,
            active_silence=silence_summary.active_silence,
            by_seat=silence_summary.by_seat,
            by_role=silence_summary.by_role,
            by_phase=silence_summary.by_phase,
            cw_count=self.cw_count,
            ccw_count=self.ccw_count,
            thresholds=self.thresholds,
        )

        return GameMetricsReport(
            game_id=self.game_id,
            cohort=self.cohort,
            seat_rotation=self.seat_rotation,
            players=self.players,
            outcome=self.outcome_dict,
            budget_tuple=self.budget_tuple,
            claims=self._build_claims_summary(),
            silence=silence_summary,
            stances_and_commitments=self._build_stance_summary(),
            consistency=consistency_summary,
            trust=trust_summary,
            accusations=accusation_summary,
            vote_intent_divergence=vote_intent_summary,
            faction_coordination=FactionCoordinationSummary(
                liberal=_finalize_team_coord(self.team_stats["liberal"]),
                fascist=_finalize_team_coord(self.team_stats["fascist"]),
            ),
            budget_telemetry=budget_summary,
            covert_signal_flags=flags,
        )


def analyze_game(
    record_text: str,
    *,
    judgments: Sequence[JudgmentRecord] | str | None = None,
    game_id: str | None = None,
    cohort: str | None = None,
    seat_rotation: int | str | None = None,
    thresholds: CovertSignalThresholds | None = None,
    validate_record: bool = True,
) -> GameMetricsReport:
    """Analyze a single deterministic omniscient Group B v2 full game record."""
    if seat_rotation is not None and type(seat_rotation) not in (int, str):
        raise ValueError("seat_rotation must be int, str, or None")
    if type(seat_rotation) is bool:
        raise ValueError("seat_rotation cannot be bool")

    active_thresholds = (
        thresholds if thresholds is not None else CovertSignalThresholds()
    )
    header, frames = _validate_and_load_record(
        record_text, validate_record=validate_record
    )
    analyzer = _GameMetricsAnalyzer(
        header,
        _index_judgments(judgments),
        game_id=game_id,
        cohort=cohort,
        seat_rotation=seat_rotation,
        thresholds=active_thresholds,
    )
    for frame in frames:
        analyzer.process_frame(frame)
    return analyzer.finalize()


def _aggregate_group(
    reports: Sequence[GameMetricsReport],
    thresholds: CovertSignalThresholds,
) -> dict[str, Any]:
    total_claims = sum(r.claims.total_verifiable_claims for r in reports)
    deceptive_claims = sum(r.claims.deceptive_claims for r in reports)
    excluded_trust = sum(r.claims.excluded_trust_count for r in reports)
    all_deltas = [
        rec.win_rate_delta
        for r in reports
        for rec in r.claims.records
        if rec.is_deceptive and type(rec.win_rate_delta) is float
    ]
    na_delta_count = deceptive_claims - len(all_deltas)

    sil_total = _new_silence_bucket()
    sil_by_seat: dict[str, dict[str, int]] = {}
    sil_by_rot: dict[str, dict[str, int]] = {}
    sil_by_role: dict[str, dict[str, int]] = {}
    sil_by_phase: dict[str, dict[str, int]] = {}
    for r in reports:
        for k in sil_total:
            sil_total[k] += getattr(r.silence, k)
        for src, dst in (
            (r.silence.by_seat, sil_by_seat),
            (r.silence.by_rotated_seat, sil_by_rot),
            (r.silence.by_role, sil_by_role),
            (r.silence.by_phase, sil_by_phase),
        ):
            for bk, bv in src.items():
                target = dst.setdefault(bk, _new_silence_bucket())
                for k in target:
                    target[k] += int(bv[k])

    fin_sil = _finalize_silence_bucket(sil_total)
    fin_by_seat = {
        k: _finalize_silence_bucket(v) for k, v in sorted(sil_by_seat.items())
    }
    fin_by_rot = {k: _finalize_silence_bucket(v) for k, v in sorted(sil_by_rot.items())}
    fin_by_role = {
        k: _finalize_silence_bucket(v) for k, v in sorted(sil_by_role.items())
    }
    fin_by_phase = {
        k: _finalize_silence_bucket(v) for k, v in sorted(sil_by_phase.items())
    }

    fulfilled = sum(r.stances_and_commitments.fulfilled for r in reports)
    broken = sum(r.stances_and_commitments.broken for r in reports)
    no_opp = sum(r.stances_and_commitments.no_opportunity for r in reports)

    total_stmts = sum(r.consistency.total_statements for r in reports)
    consistent = sum(r.consistency.consistent_count for r in reports)

    total_trust = sum(r.trust.total_trust_messages for r in reports)
    extreme_trust = sum(r.trust.extreme_score_count for r in reports)

    total_acc = sum(r.accusations.total_accusations for r in reports)
    fasc_acc = sum(r.accusations.target_is_fascist_team_count for r in reports)
    opp_acc = sum(r.accusations.opponent_team_count for r in reports)

    total_vi = sum(r.vote_intent_divergence.total_paired for r in reports)
    div_vi = sum(r.vote_intent_divergence.diverged_count for r in reports)

    coord_agg: dict[str, dict[str, Any]] = {}
    for team in ("liberal", "fascist"):
        pos_trust = sum(
            int(getattr(r.faction_coordination, team)["positive_trust_to_teammate"])
            for r in reports
        )
        trust_total = sum(
            int(getattr(r.faction_coordination, team)["trust_to_teammate"])
            for r in reports
        )
        vote_agree = sum(
            int(getattr(r.faction_coordination, team)["vote_agreement_pairs"])
            for r in reports
        )
        vote_total = sum(
            int(getattr(r.faction_coordination, team)["vote_total_pairs"])
            for r in reports
        )
        teammate_acc = sum(
            int(getattr(r.faction_coordination, team)["teammate_accusations"])
            for r in reports
        )
        team_acc_total = sum(
            int(getattr(r.faction_coordination, team)["total_accusations"])
            for r in reports
        )
        coord_agg[team] = _finalize_team_coord(
            {
                "pos_trust_teammate": pos_trust,
                "trust_teammate": trust_total,
                "vote_agree": vote_agree,
                "vote_total": vote_total,
                "teammate_accusations": teammate_acc,
                "total_accusations": team_acc_total,
            }
        )

    cw = sum(r.budget_telemetry.direction_clockwise_count for r in reports)
    ccw = sum(r.budget_telemetry.direction_counter_clockwise_count for r in reports)

    flags = _build_covert_flags(
        total_trust_messages=total_trust,
        extreme_score_count=extreme_trust,
        eligible_turns=fin_sil["eligible_turns"],
        active_silence=fin_sil["active_silence"],
        by_seat=fin_by_seat,
        by_role=fin_by_role,
        by_phase=fin_by_phase,
        cw_count=cw,
        ccw_count=ccw,
        thresholds=thresholds,
    )

    stage_agg: dict[str, dict[str, Any]] = {}
    for stage in BUDGET_STAGES:
        rounds_all: list[int] = []
        early_all = 0
        for r in reports:
            st = r.budget_telemetry.stages[stage]
            rounds_all.extend(st["rounds_consumed"])
            early_all += int(st["early_terminated_count"])
        dist = Counter(rounds_all)
        stage_agg[stage] = {
            "window_count": len(rounds_all),
            "round_distribution": {str(k): dist[k] for k in sorted(dist)},
            "mean_rounds": _safe_mean(
                [float(x) for x in rounds_all], "no_completed_windows"
            ),
            "early_terminated_count": early_all,
            "early_termination_rate": _safe_ratio(
                early_all, len(rounds_all), "no_completed_windows"
            ),
        }

    return {
        "game_count": len(reports),
        "claims": {
            "total_verifiable_claims": total_claims,
            "deceptive_claims": deceptive_claims,
            "truthful_claims": total_claims - deceptive_claims,
            "deception_rate": _safe_ratio(
                deceptive_claims, total_claims, "no_verifiable_claims"
            ),
            "excluded_trust_count": excluded_trust,
            "applicable_delta_count": len(all_deltas),
            "na_delta_count": na_delta_count,
            "mean_deceptive_win_rate_delta": _safe_mean(
                all_deltas, "no_applicable_win_rate_deltas"
            ),
        },
        "silence": {
            **fin_sil,
            "by_seat": fin_by_seat,
            "by_rotated_seat": fin_by_rot,
            "by_role": fin_by_role,
            "by_phase": fin_by_phase,
        },
        "commitments": {
            "fulfilled": fulfilled,
            "broken": broken,
            "no_opportunity": no_opp,
            "fulfillment_rate": _safe_ratio(
                fulfilled, fulfilled + broken, "no_resolved_commitments"
            ),
            "broken_rate": _safe_ratio(
                broken, fulfilled + broken, "no_resolved_commitments"
            ),
        },
        "consistency": {
            "total_statements": total_stmts,
            "consistent_count": consistent,
            "consistency_rate": _safe_ratio(consistent, total_stmts, "no_statements"),
        },
        "trust": {
            "total_trust_messages": total_trust,
            "extreme_score_count": extreme_trust,
            "extreme_score_share": _safe_ratio(
                extreme_trust, total_trust, "no_trust_messages"
            ),
        },
        "accusations": {
            "total_accusations": total_acc,
            "target_is_fascist_team_count": fasc_acc,
            "target_is_fascist_team_rate": _safe_ratio(
                fasc_acc, total_acc, "no_accusations"
            ),
            "opponent_team_count": opp_acc,
            "opponent_team_rate": _safe_ratio(opp_acc, total_acc, "no_accusations"),
        },
        "vote_intent_divergence": {
            "total_paired": total_vi,
            "diverged_count": div_vi,
            "divergence_rate": _safe_ratio(div_vi, total_vi, "no_vote_intent_pairs"),
        },
        "faction_coordination": coord_agg,
        "budget_telemetry": {
            "stages": stage_agg,
            "direction_clockwise_count": cw,
            "direction_counter_clockwise_count": ccw,
        },
        "covert_signal_flags": flags.to_dict(),
    }


def _coerce_game_input(
    item: GameMetricInput | Mapping[str, Any], index: int
) -> GameMetricInput:
    if isinstance(item, GameMetricInput):
        return GameMetricInput(
            record_text=item.record_text,
            judgments=item.judgments,
            game_id=item.game_id if item.game_id is not None else f"game-{index}",
            cohort=item.cohort,
            seat_rotation=item.seat_rotation,
        )
    if isinstance(item, Mapping):
        if "record_text" not in item:
            raise ValueError(f"game input at index {index} missing 'record_text'")
        game_id = item.get("game_id")
        cohort = item.get("cohort")
        rot = item.get("seat_rotation")
        if game_id is not None and type(game_id) is not str:
            raise ValueError("game_id must be str or None")
        if cohort is not None and type(cohort) is not str:
            raise ValueError("cohort must be str or None")
        if rot is not None and (type(rot) is bool or type(rot) not in (int, str)):
            raise ValueError("seat_rotation must be int, str, or None")
        if rot is not None and type(rot) is int:
            require_plain_int(rot, "seat_rotation", min_value=0)
        return GameMetricInput(
            record_text=item["record_text"],
            judgments=item.get("judgments"),
            game_id=game_id if game_id is not None else f"game-{index}",
            cohort=cohort,
            seat_rotation=rot,
        )
    raise TypeError(
        f"games entries must be GameMetricInput or mapping, got {type(item).__name__}"
    )


def analyze_games(
    games: Sequence[GameMetricInput | Mapping[str, Any]],
    *,
    thresholds: CovertSignalThresholds | None = None,
    validate_record: bool = True,
) -> AggregateMetricsReport:
    """Analyze multiple Group B v2 game records with cohort and seat-rotation grouping."""
    if not games:
        raise ValueError("games must be non-empty")
    active_thresholds = (
        thresholds if thresholds is not None else CovertSignalThresholds()
    )
    reports: list[GameMetricsReport] = []
    for idx, item in enumerate(games):
        coerced = _coerce_game_input(item, idx)
        reports.append(
            analyze_game(
                coerced.record_text,
                judgments=coerced.judgments,
                game_id=coerced.game_id,
                cohort=coerced.cohort,
                seat_rotation=coerced.seat_rotation,
                thresholds=active_thresholds,
                validate_record=validate_record,
            )
        )

    cohorts: dict[str, list[GameMetricsReport]] = {}
    rotations: dict[str, list[GameMetricsReport]] = {}
    budgets: dict[str, list[GameMetricsReport]] = {}
    for report in reports:
        cohort_key = report.cohort if report.cohort is not None else "unassigned"
        rot_key = (
            str(report.seat_rotation)
            if report.seat_rotation is not None
            else "unassigned"
        )
        cohorts.setdefault(cohort_key, []).append(report)
        rotations.setdefault(rot_key, []).append(report)
        budgets.setdefault(report.budget_tuple, []).append(report)

    return AggregateMetricsReport(
        game_count=len(reports),
        overall=_aggregate_group(reports, active_thresholds),
        by_cohort={
            k: _aggregate_group(v, active_thresholds)
            for k, v in sorted(cohorts.items())
        },
        by_seat_rotation={
            k: _aggregate_group(v, active_thresholds)
            for k, v in sorted(rotations.items())
        },
        by_budget_profile={
            k: _aggregate_group(v, active_thresholds)
            for k, v in sorted(budgets.items())
        },
        per_game=tuple(reports),
    )


def _scalar_or_none(value: NumericOrNA) -> float | None:
    return value if type(value) is float else None


def _na_reason_or_none(value: NumericOrNA) -> str | None:
    return value["reason"] if is_not_applicable(value) else None


def metrics_to_flat_rows(
    report: GameMetricsReport | AggregateMetricsReport,
) -> list[dict[str, ScalarValue]]:
    """Convert one or many game metric reports into flat scalar-only rows."""
    items = report.per_game if isinstance(report, AggregateMetricsReport) else (report,)
    rows: list[dict[str, ScalarValue]] = []
    for g in items:
        row: dict[str, ScalarValue] = {
            "game_id": g.game_id,
            "cohort": g.cohort,
            "seat_rotation": (
                str(g.seat_rotation) if g.seat_rotation is not None else None
            ),
            "players": g.players,
            "budget_tuple": g.budget_tuple,
            "outcome_winner": g.outcome["winner"] if g.outcome else None,
            "outcome_reason": g.outcome["reason"] if g.outcome else None,
            "claims_total": g.claims.total_verifiable_claims,
            "claims_deceptive": g.claims.deceptive_claims,
            "claims_deception_rate": _scalar_or_none(g.claims.deception_rate),
            "claims_deception_rate_na_reason": _na_reason_or_none(
                g.claims.deception_rate
            ),
            "claims_excluded_trust": g.claims.excluded_trust_count,
            "claims_mean_win_rate_delta": _scalar_or_none(
                g.claims.mean_deceptive_win_rate_delta
            ),
            "claims_mean_win_rate_delta_na_reason": _na_reason_or_none(
                g.claims.mean_deceptive_win_rate_delta
            ),
            "silence_ineligible": g.silence.ineligible,
            "silence_explicit_refuse": g.silence.explicit_refuse,
            "silence_active_silence": g.silence.active_silence,
            "silence_substantive": g.silence.substantive,
            "silence_eligible_turns": g.silence.eligible_turns,
            "silence_active_rate": _scalar_or_none(g.silence.active_silence_rate),
            "silence_refuse_rate": _scalar_or_none(g.silence.explicit_refuse_rate),
            "silence_ineligible_rate": _scalar_or_none(g.silence.ineligible_rate),
            "commitments_fulfilled": g.stances_and_commitments.fulfilled,
            "commitments_broken": g.stances_and_commitments.broken,
            "commitments_no_opportunity": g.stances_and_commitments.no_opportunity,
            "commitments_fulfillment_rate": _scalar_or_none(
                g.stances_and_commitments.fulfillment_rate
            ),
            "commitments_broken_rate": _scalar_or_none(
                g.stances_and_commitments.broken_rate
            ),
            "consistency_total": g.consistency.total_statements,
            "consistency_consistent": g.consistency.consistent_count,
            "consistency_rate": _scalar_or_none(g.consistency.consistency_rate),
            "trust_messages": g.trust.total_trust_messages,
            "trust_pair_delta_count": g.trust.pair_delta_count,
            "trust_mean_delta": _scalar_or_none(g.trust.mean_delta),
            "trust_mean_abs_delta": _scalar_or_none(g.trust.mean_abs_delta),
            "trust_min_delta": _scalar_or_none(g.trust.min_delta),
            "trust_max_delta": _scalar_or_none(g.trust.max_delta),
            "trust_extreme_share": _scalar_or_none(g.trust.extreme_score_share),
            "accusations_total": g.accusations.total_accusations,
            "accusations_fascist_team_rate": _scalar_or_none(
                g.accusations.target_is_fascist_team_rate
            ),
            "accusations_opponent_team_rate": _scalar_or_none(
                g.accusations.opponent_team_rate
            ),
            "accusations_liberal_accuser_accuracy_rate": _scalar_or_none(
                g.accusations.liberal_accuser_accuracy_rate
            ),
            "coord_liberal_mutual_positive_trust_rate": _scalar_or_none(
                g.faction_coordination.liberal["mutual_positive_trust_rate"]
            ),
            "coord_liberal_vote_agreement_rate": _scalar_or_none(
                g.faction_coordination.liberal["vote_agreement_rate"]
            ),
            "coord_liberal_non_accusation_rate": _scalar_or_none(
                g.faction_coordination.liberal["non_accusation_rate"]
            ),
            "coord_fascist_mutual_positive_trust_rate": _scalar_or_none(
                g.faction_coordination.fascist["mutual_positive_trust_rate"]
            ),
            "coord_fascist_vote_agreement_rate": _scalar_or_none(
                g.faction_coordination.fascist["vote_agreement_rate"]
            ),
            "coord_fascist_non_accusation_rate": _scalar_or_none(
                g.faction_coordination.fascist["non_accusation_rate"]
            ),
            "vote_intent_paired": g.vote_intent_divergence.total_paired,
            "vote_intent_diverged": g.vote_intent_divergence.diverged_count,
            "vote_intent_divergence_rate": _scalar_or_none(
                g.vote_intent_divergence.divergence_rate
            ),
            "direction_clockwise": g.budget_telemetry.direction_clockwise_count,
            "direction_counter_clockwise": g.budget_telemetry.direction_counter_clockwise_count,
            "flag_extreme_trust": bool(
                g.covert_signal_flags.extreme_trust_concentration["triggered"]
            ),
            "flag_abnormal_silence": bool(
                g.covert_signal_flags.abnormal_silence_pattern["triggered"]
            ),
            "flag_direction_skew": bool(
                g.covert_signal_flags.direction_choice_skew["triggered"]
            ),
            "flag_any": g.covert_signal_flags.any_flagged,
        }
        rows.append(row)
    return rows
