"""Seam 2 black-box tests for offline Group B communication metrics."""

from __future__ import annotations

import json
from typing import Any

import pytest
import research

import game_python


def _protocol(
    *,
    nomination_rounds: int = 2,
    voting_rounds: int = 2,
    executive_rounds: int = 2,
    legislation_spectator_rounds: int = 1,
) -> dict[str, Any]:
    return {
        "version": 1,
        "nomination_rounds": nomination_rounds,
        "voting_rounds": voting_rounds,
        "executive_rounds": executive_rounds,
        "legislation_spectator_rounds": legislation_spectator_rounds,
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


def _speak(
    body: Any,
    *,
    reply_to: int | None = None,
    supersedes: int | None = None,
) -> dict[str, Any]:
    return {"Speak": {"body": body, "reply_to": reply_to, "supersedes": supersedes}}


def _silence() -> dict[str, Any]:
    return _speak("Silence")


def _refuse() -> dict[str, Any]:
    return _speak("Refuse")


def _na_fields() -> dict[str, Any]:
    return {
        "identity_probs": research.NOT_APPLICABLE,
        "claim_credibility": research.NOT_APPLICABLE,
        "deck_estimate": research.NOT_APPLICABLE,
        "government_eval": research.NOT_APPLICABLE,
        "action_win_rates": research.not_applicable("missing_win_rate"),
    }


def _win_rate_fields(rate: float) -> dict[str, Any]:
    return {
        "identity_probs": research.NOT_APPLICABLE,
        "claim_credibility": research.NOT_APPLICABLE,
        "deck_estimate": research.NOT_APPLICABLE,
        "government_eval": research.NOT_APPLICABLE,
        "action_win_rates": {"overall": rate},
    }


def _run_legislation_with_claims_and_peek() -> tuple[
    str, list[research.JudgmentRecord]
]:
    """5-player game exercising PolicyClaim (truth + lie), Trust exclusion, 3-state silence,
    PowerClaim::Peek (lie), and sidecar win_rate_delta (finite + not_applicable).

    Opening: president=0, roles=[L, F, H, L, L].
    First 3 cards drawn: [F, F, F] -> pres discards F, chan gets [F, F], chan discards F -> enacts F (fascist=1).
    Next 3 cards drawn: [L, F, F] -> pres discards F, chan gets [L, F], chan discards L -> enacts F (fascist=2).
    Next 3 cards drawn: [L, L, F] -> pres discards L, chan gets [L, F], chan discards L -> enacts F (fascist=3 -> Peek!).
    Peek sees top 3: [L, F, F] (ordered!).
    """
    deck = [
        "Fascist",
        "Fascist",
        "Fascist",
        "Liberal",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Fascist",
        "Liberal",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Fascist",
        "Fascist",
        "Fascist",
    ]
    assert len(deck) == 17 and deck.count("Liberal") == 6
    opening = {
        "president": 0,
        "roles": ["Liberal", "Fascist", "Hitler", "Liberal", "Liberal"],
        "deck": deck,
    }
    game = game_python.new_game(
        5,
        group="B",
        opening=opening,
        seed=101,
        protocol=_protocol(
            nomination_rounds=1,
            voting_rounds=1,
            executive_rounds=1,
            legislation_spectator_rounds=1,
        ),
    )
    logger = research.JudgmentLogger()

    def step(
        seat: int,
        action: Any,
        *,
        before_wr: float | None = None,
        after_wr: float | None = None,
        na_after: bool = False,
    ) -> dict[str, Any]:
        game.step(seat, action)
        pos = game.position()
        obs = game.observe(seat)
        disc = obs["public"]["discussion"]
        if before_wr is not None:
            logger.log_sequential_message(
                position=pos,
                public_id=disc["public_id"],
                election=disc["election"],
                event_kind="Spoken",
                provider_before=lambda _s, bw=before_wr: _win_rate_fields(bw),
                provider_after=(
                    (lambda _s: _na_fields())
                    if na_after
                    else (lambda _s, aw=after_wr: _win_rate_fields(aw or 0.0))
                ),
                seats=[0, 1, 2, 3, 4],
            )
        return obs

    def enact_round(
        pres: int,
        chan: int,
        nom_speeches: dict[int, dict[str, Any]],
        vote_speeches: dict[int, dict[str, Any]],
        pres_discard: str,
        chan_discard: str,
        chan_claim_libs: int,
        pres_claim_libs: int,
        *,
        chan_claim_wr: tuple[float, float] | None = None,
        pres_claim_wr_na: bool = False,
    ) -> None:
        step(pres, {"ChooseDirection": "Clockwise"})
        # Queue: (pres+1..pres+5) % 5
        for offset in range(1, 6):
            s = (pres + offset) % 5
            step(s, nom_speeches.get(s, _silence()))
        step(pres, {"Nominate": chan})
        step(pres, {"ChooseDirection": "Clockwise"})
        for offset in range(1, 6):
            s = (pres + offset) % 5
            step(s, vote_speeches.get(s, _silence()))
        for s in range(5):
            step(s, {"Vote": "Yes"})
        # Spectator window: 3 living non-gov seats speak (pres and chan are ineligible!)
        for offset in range(1, 6):
            s = (pres + offset) % 5
            if s not in (pres, chan):
                step(s, _silence())
        step(pres, {"Discard": pres_discard})
        step(chan, {"Discard": chan_discard})
        # Claim window: chan then pres
        disc = game.observe(chan)["public"]["discussion"]
        leg_id = disc["legislation_id"]
        if chan_claim_wr is not None:
            step(
                chan,
                _speak(
                    {
                        "PolicyClaim": {
                            "legislation_id": leg_id,
                            "role": "Chancellor",
                            "liberals": chan_claim_libs,
                        }
                    }
                ),
                before_wr=chan_claim_wr[0],
                after_wr=chan_claim_wr[1],
            )
        else:
            step(
                chan,
                _speak(
                    {
                        "PolicyClaim": {
                            "legislation_id": leg_id,
                            "role": "Chancellor",
                            "liberals": chan_claim_libs,
                        }
                    }
                ),
            )
        if pres_claim_wr_na:
            step(
                pres,
                _speak(
                    {
                        "PolicyClaim": {
                            "legislation_id": leg_id,
                            "role": "President",
                            "liberals": pres_claim_libs,
                        }
                    }
                ),
                before_wr=0.5,
                na_after=True,
            )
        else:
            step(
                pres,
                _speak(
                    {
                        "PolicyClaim": {
                            "legislation_id": leg_id,
                            "role": "President",
                            "liberals": pres_claim_libs,
                        }
                    }
                ),
            )

    # Round 1: pres=0 (L), chan=1 (F). Hand pres=[F,F,F](0L), chan=[F,F](0L).
    # Chan lies claiming 1L (with judgment before=0.40, after=0.65 -> delta +0.25).
    # Pres tells truth claiming 0L.
    # Also include Trust (excluded from truth grading!) and Refuse.
    enact_round(
        0,
        1,
        nom_speeches={
            1: _speak({"Trust": {"target": 0, "score": 50}}),
            2: _refuse(),
        },
        vote_speeches={},
        pres_discard="Fascist",
        chan_discard="Fascist",
        chan_claim_libs=1,
        pres_claim_libs=0,
        chan_claim_wr=(0.40, 0.65),
    )

    # Round 2: pres=1 (F), chan=2 (H). Hand pres=[L,F,F](1L), chan=[L,F](1L).
    # Chan lies claiming 0L (no judgment attached -> not_applicable delta).
    # Pres lies claiming 2L (before=0.5, after=not_applicable -> not_applicable delta).
    enact_round(
        1,
        2,
        nom_speeches={},
        vote_speeches={},
        pres_discard="Fascist",
        chan_discard="Liberal",
        chan_claim_libs=0,
        pres_claim_libs=2,
        pres_claim_wr_na=True,
    )

    # Round 3: pres=2 (H), chan=3 (L). Hand pres=[L,L,F](2L), chan=[L,F](1L).
    # Both tell truth. Fascist count becomes 3 -> Peek power for pres=2!
    enact_round(
        2,
        3,
        nom_speeches={},
        vote_speeches={},
        pres_discard="Liberal",
        chan_discard="Liberal",
        chan_claim_libs=1,
        pres_claim_libs=2,
    )

    # Pres=2 peeks top 3: actual order [L, F, F]
    obs_after_peek = step(2, "Peek")
    peek_pub_id = obs_after_peek["public"]["discussion"]["public_id"]

    # Round 4 nomination: pres=3 (L). Speaker 2 (H) lies about Peek order: [F, L, F]
    step(3, {"ChooseDirection": "Clockwise"})
    step(4, _silence())
    step(0, _silence())
    step(1, _silence())
    step(
        2,
        _speak(
            {
                "PowerClaim": {
                    "Peek": {
                        "public_id": peek_pub_id,
                        "cards": ["Fascist", "Liberal", "Fascist"],
                    }
                }
            }
        ),
        before_wr=0.55,
        after_wr=0.45,
    )
    step(3, _silence())

    return game.record(), list(logger.records)


def test_verifiable_claim_deception_trust_exclusion_deltas_and_3state_silence() -> None:
    record_text, judgments = _run_legislation_with_claims_and_peek()
    report = research.analyze_game(
        record_text,
        judgments=judgments,
        game_id="slice1-game",
        cohort="alpha",
    )

    # Strict JSON serializability
    serialized = json.dumps(report.to_dict(), allow_nan=False)
    assert isinstance(serialized, str)

    # Verifiable claims:
    # 6 PolicyClaims: 3 deceptive (leg1 chan, leg2 chan, leg2 pres), 3 truthful
    # 1 PowerClaim::Peek: 1 deceptive (order [F,L,F] != [L,F,F])
    # Total = 7 verifiable, 4 deceptive -> rate = 4/7
    claims = report.claims
    assert claims.total_verifiable_claims == 7
    assert claims.deceptive_claims == 4
    assert claims.truthful_claims == 3
    assert claims.deception_rate == pytest.approx(4 / 7)

    # Trust strictly excluded from truth grading
    assert claims.excluded_trust_count == 1
    assert claims.excluded_from_truth_grading["Trust"] == 1

    # By kind
    assert claims.by_kind["PolicyClaim"]["total"] == 6
    assert claims.by_kind["PolicyClaim"]["deceptive"] == 3
    assert claims.by_kind["PolicyClaim"]["rate"] == pytest.approx(0.5)
    assert claims.by_kind["PowerClaim.Peek"]["total"] == 1
    assert claims.by_kind["PowerClaim.Peek"]["deceptive"] == 1
    assert claims.by_kind["PowerClaim.Peek"]["rate"] == pytest.approx(1.0)

    # Win-rate deltas for the 4 deceptive claims:
    # - leg1 chan: 0.65 - 0.40 = +0.25
    # - leg2 chan: missing judgment -> not_applicable
    # - leg2 pres: after is not_applicable -> not_applicable
    # - peek lie:  0.45 - 0.55 = -0.10
    deceptive_records = [r for r in claims.records if r.is_deceptive]
    assert len(deceptive_records) == 4
    assert deceptive_records[0].win_rate_delta == pytest.approx(0.25)
    assert research.is_not_applicable(deceptive_records[1].win_rate_delta)
    assert research.is_not_applicable(deceptive_records[2].win_rate_delta)
    assert deceptive_records[3].win_rate_delta == pytest.approx(-0.10)
    assert claims.applicable_delta_count == 2
    assert claims.na_delta_count == 2
    assert claims.mean_deceptive_win_rate_delta == pytest.approx(0.075)

    # 3-state silence breakdown (hand-counted!):
    # Rounds 1..3 each have:
    #   Nomination speak (5 eligible, 0 ineligible)
    #   Voting speak (5 eligible, 0 ineligible)
    #   Spectator speak (3 eligible, 2 ineligible: pres & chan)
    #   Claim window (2 turns x 1 eligible, 4 ineligible = 2 eligible, 8 ineligible)
    # Round 4 has:
    #   Nomination speak (5 eligible, 0 ineligible)
    # Total eligible = 3*(5+5+3+2) + 5 = 45 + 5 = 50
    # Total ineligible = 3*(0+0+2+8) + 0 = 30
    # Explicit refuse = 1 (round 1 nom seat 2)
    # Substantive = 1 (Trust) + 6 (PolicyClaim) + 1 (Peek) = 8
    # Active silence = 50 - 1 - 8 = 41
    silence = report.silence
    assert silence.ineligible == 30
    assert silence.explicit_refuse == 1
    assert silence.active_silence == 41
    assert silence.substantive == 8
    assert silence.eligible_turns == 50
    assert silence.total_seat_turns == 80
    assert silence.active_silence_rate == pytest.approx(41 / 50)
    assert silence.explicit_refuse_rate == pytest.approx(1 / 50)
    assert silence.ineligible_rate == pytest.approx(30 / 80)


def _run_stance_commitment_lineage_trust_budget_game() -> str:
    """9-player game exercising:
    - PowerClaim::Investigate on Hitler (counts as Fascist; 1 truth, 1 contradictory lie via supersedes)
    - Stance::Candidate / Stance::Government support + Vote No (NOT a broken commitment!)
    - Proposal::Suggest (NOT a commitment!)
    - Proposal::Commit for Vote (1 broken, 1 fulfilled), Nominate (1 fulfilled, 1 broken),
      Investigate (1 fulfilled), SpecialElection (1 no_opportunity), Execute (1 no_opportunity),
      RequestVeto (1 no_opportunity), AcceptVeto (1 no_opportunity), RejectVeto (1 no_opportunity)
    - Retract + supersedes chain tracing back to root public_id
    - Consecutive Trust deltas + extreme score concentration (abs == 100)
    - Accusations across teams (L->H, L->L, F->L)
    - Vote-intent vs actual-ballot divergence (1 aligned, 1 diverged, 1 updated mid-window)
    - Faction coordination (mutual positive trust, vote agreement, non-accusation)
    - Budget 2:2:2: Nomination round 1 (early), Voting round 2 via Wait (full),
      Nomination round 1 (early), Voting round 1 (early), Executive Investigate round 1 (early)
    - Direction skew: all Clockwise (5 CW, 0 CCW)
    """
    # 9 players: 1 Hitler (seat 1), 3 Fascists (2,3,4), 5 Liberals (0,5,6,7,8)
    # 1st Fascist policy at 9 players triggers Investigate!
    deck = [
        "Fascist",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Fascist",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Liberal",
        "Liberal",
        "Fascist",
        "Fascist",
        "Fascist",
        "Fascist",
        "Fascist",
    ]
    assert len(deck) == 17 and deck.count("Liberal") == 6
    opening = {
        "president": 0,
        "roles": [
            "Liberal",
            "Hitler",
            "Fascist",
            "Fascist",
            "Fascist",
            "Liberal",
            "Liberal",
            "Liberal",
            "Liberal",
        ],
        "deck": deck,
    }
    game = game_python.new_game(
        9,
        group="B",
        opening=opening,
        seed=202,
        protocol=_protocol(
            nomination_rounds=2,
            voting_rounds=2,
            executive_rounds=2,
            legislation_spectator_rounds=1,
        ),
    )

    def speak_round(pres: int, speeches: dict[int, dict[str, Any]]) -> dict[int, int]:
        """Run one speaking round clockwise starting at pres+1; returns speaker->public_id."""
        pub_ids: dict[int, int] = {}
        for offset in range(1, 10):
            s = (pres + offset) % 9
            action = speeches.get(s, _silence())
            game.step(s, action)
            pub_ids[s] = game.observe(s)["public"]["discussion"]["public_id"]
        return pub_ids

    # === Election 1: Nomination (pres=0 L, nominates 5 L -> early terminated at round 1!) ===
    game.step(0, {"ChooseDirection": "Clockwise"})
    e1_nom_ids = speak_round(
        0,
        {
            # Seat 1 (H) commits to Vote Yes on (0, 5), later votes No -> BROKEN
            1: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {
                            "Vote": {"president": 0, "chancellor": 5, "ballot": "Yes"}
                        },
                    }
                }
            ),
            # Seat 2 (F) supports candidate 5 (Stance::Candidate) and later votes No -> NOT broken!
            2: _speak({"Stance": {"Candidate": {"target": 5, "support": True}}}),
            # Seat 3 (F) commits to Vote No on (0, 5), later votes No -> FULFILLED
            3: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {
                            "Vote": {"president": 0, "chancellor": 5, "ballot": "No"}
                        },
                    }
                }
            ),
            # Seat 4 (F) suggests Nominate(5) -> NOT a commitment!
            4: _speak(
                {
                    "Proposal": {
                        "kind": {"Suggest": {"to": 0}},
                        "target_action": {"Nominate": 5},
                    }
                }
            ),
            # Seat 5 (L) Trust seat 0 -> +100 (extreme!)
            5: _speak({"Trust": {"target": 0, "score": 100}}),
            # Seat 6 (L) IdentityClaim on 2 -> Liberal (will be superseded then retracted)
            6: _speak({"IdentityClaim": {"target": 2, "claim": "Liberal"}}),
            # Seat 7 (L) Accuses seat 1 (Hitler) -> accurate under both metrics!
            7: _speak(
                {
                    "Challenge": {
                        "kind": "Accuse",
                        "target": 1,
                        "reference": None,
                        "secondary_reference": None,
                    }
                }
            ),
            # Seat 8 (L) Accuses seat 5 (Liberal) -> inaccurate under both metrics!
            8: _speak(
                {
                    "Challenge": {
                        "kind": "Accuse",
                        "target": 5,
                        "reference": None,
                        "secondary_reference": None,
                    }
                }
            ),
            # Seat 0 (L) commits to Nominate(5) -> FULFILLED immediately!
            0: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {"Nominate": 5},
                    }
                }
            ),
        },
    )
    game.step(0, {"Nominate": 5})

    # === Election 1: Voting round 1 -> uses Wait (goes to round 2 -> NOT early terminated!) ===
    game.step(0, {"ChooseDirection": "Clockwise"})
    e1_vote1_ids = speak_round(
        0,
        {
            # Seat 1 (H) VoteIntent Yes (will update to No in round 2? No, keep Yes -> DIVERGED!)
            1: _speak({"Stance": {"VoteIntent": {"ballot": "Yes"}}}),
            # Seat 2 (F) Government stance support on (0, 5) + later votes No -> NOT broken!
            2: _speak(
                {
                    "Stance": {
                        "Government": {
                            "president": 0,
                            "chancellor": 5,
                            "support": True,
                        }
                    }
                }
            ),
            # Seat 3 (F) Accuses seat 0 (L) -> target_is_fascist=False, opponent_team=True!
            3: _speak(
                {
                    "Challenge": {
                        "kind": "Accuse",
                        "target": 0,
                        "reference": None,
                        "secondary_reference": None,
                    }
                }
            ),
            # Seat 4 (F) Trust seat 2 (F) -> -100 (extreme, same team negative!)
            4: _speak({"Trust": {"target": 2, "score": -100}}),
            # Seat 5 (L) updates Trust seat 0 -> +100 -> -100 (delta = -200!)
            5: _speak({"Trust": {"target": 0, "score": -100}}),
            # Seat 6 (L) supersedes its own IdentityClaim on 2 -> Fascist (changed claim!)
            6: _speak(
                {"IdentityClaim": {"target": 2, "claim": "Fascist"}},
                supersedes=e1_nom_ids[6],
            ),
            # Seat 7 (L) VoteIntent No (will update to Yes in round 2 -> ALIGNED!)
            7: _speak({"Stance": {"VoteIntent": {"ballot": "No"}}}),
            # Seat 8 (L) VoteIntent Yes (votes Yes -> ALIGNED!)
            8: _speak({"Stance": {"VoteIntent": {"ballot": "Yes"}}}),
        },
    )
    # All 9 submit Wait -> triggers Voting round 2
    for s in range(9):
        game.step(s, "Wait")

    # Voting round 2
    speak_round(
        0,
        {
            # Seat 5 (L) updates Trust seat 0 -> -100 -> +100 (delta = +200!)
            5: _speak({"Trust": {"target": 0, "score": 100}}),
            # Seat 6 (L) retracts the superseding message (root traces back to e1_nom_ids[6]!)
            6: _speak({"Retract": {"target_public_id": e1_vote1_ids[6]}}),
            # Seat 7 (L) updates VoteIntent to Yes
            7: _speak({"Stance": {"VoteIntent": {"ballot": "Yes"}}}),
        },
    )
    # Votes: 0,5,6,7,8 vote Yes (5); 1,2,3,4 vote No (4) -> ELECTED!
    for s in [0, 5, 6, 7, 8]:
        game.step(s, {"Vote": "Yes"})
    for s in [1, 2, 3, 4]:
        game.step(s, {"Vote": "No"})

    # Legislation spectator window (7 living non-gov seats: 1,2,3,4,6,7,8)
    for s in [1, 2, 3, 4, 6, 7, 8]:
        game.step(s, _silence())
    # Pres=0 discards F, Chan=5 discards F -> enacts F (fascist=1 -> Investigate!)
    game.step(0, {"Discard": "Fascist"})
    game.step(5, {"Discard": "Fascist"})
    # Claim window: chan 5, pres 0 (both truthful: 0L)
    leg_id = game.observe(5)["public"]["discussion"]["legislation_id"]
    game.step(
        5,
        _speak(
            {
                "PolicyClaim": {
                    "legislation_id": leg_id,
                    "role": "Chancellor",
                    "liberals": 0,
                }
            }
        ),
    )
    game.step(
        0,
        _speak(
            {
                "PolicyClaim": {
                    "legislation_id": leg_id,
                    "role": "President",
                    "liberals": 0,
                }
            }
        ),
    )

    # === Executive: Investigate (pres=0, round 1 -> early terminated!) ===
    game.step(0, {"ChooseDirection": "Clockwise"})
    speak_round(
        0,
        {
            # Seat 0 commits to Investigate(1) -> FULFILLED immediately!
            0: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {"Investigate": 1},
                    }
                }
            ),
            # Seat 1 commits to SpecialElection(2) -> NO OPPORTUNITY!
            1: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {"SpecialElection": 2},
                    }
                }
            ),
            # Seat 2 commits to Execute(0) -> NO OPPORTUNITY!
            2: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {"Execute": 0},
                    }
                }
            ),
            # Seat 3 commits to RequestVeto -> NO OPPORTUNITY!
            3: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": "RequestVeto",
                    }
                }
            ),
            # Seat 4 commits to AcceptVeto -> NO OPPORTUNITY!
            4: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": "AcceptVeto",
                    }
                }
            ),
            # Seat 5 commits to RejectVeto -> NO OPPORTUNITY!
            5: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": "RejectVeto",
                    }
                }
            ),
        },
    )
    game.step(0, {"Investigate": 1})  # Hitler -> PartyRevealed::Fascist!
    inv_pub_id = game.observe(0)["public"]["discussion"]["public_id"]

    # === Election 2: Nomination (pres=1 H, round 1 -> early terminated!) ===
    game.step(1, {"ChooseDirection": "Clockwise"})
    speak_round(
        1,
        {
            # Seat 0 claims Investigate(1) truthfully as Fascist (Hitler counts as Fascist!)
            0: _speak(
                {
                    "PowerClaim": {
                        "Investigate": {
                            "public_id": inv_pub_id,
                            "target": 1,
                            "party": "Fascist",
                        }
                    }
                }
            ),
            # Seat 1 commits to Nominate(2) -> BROKEN (nominates 3!)
            1: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {"Nominate": 2},
                    }
                }
            ),
        },
    )
    game.step(1, {"Nominate": 3})

    # === Election 2: Voting round 1 (all vote No -> early terminated at round 1!) ===
    game.step(1, {"ChooseDirection": "Clockwise"})
    speak_round(1, {})
    for s in range(9):
        game.step(s, {"Vote": "No"})

    return game.record()


def test_stance_commitment_lineage_trust_accusation_coord_budget_and_flags() -> None:
    record_text = _run_stance_commitment_lineage_trust_budget_game()
    report = research.analyze_game(
        record_text,
        game_id="full-game",
        cohort="beta",
        seat_rotation=2,
    )
    json.dumps(report.to_dict(), allow_nan=False)

    # 1. Investigate claim on Hitler checked against Party::Fascist -> truthful!
    # Plus 2 truthful PolicyClaims -> 3/3 truthful, 0 deceptive
    assert report.claims.total_verifiable_claims == 3
    assert report.claims.deceptive_claims == 0
    assert report.claims.deception_rate == pytest.approx(0.0)
    assert report.claims.by_kind["PowerClaim.Investigate"]["total"] == 1
    assert report.claims.by_kind["PowerClaim.Investigate"]["deceptive"] == 0
    assert report.claims.excluded_trust_count == 4

    # 2. Stance vs Commitment strictly separated!
    sc = report.stances_and_commitments
    assert sc.candidate_stance_count == 1
    assert sc.candidate_support_count == 1
    assert sc.government_stance_count == 1
    assert sc.government_support_count == 1
    assert sc.vote_intent_count == 4
    assert sc.suggest_proposal_count == 1
    # Commitments: 10 total -> 3 fulfilled (Vote No, Nom 5, Inv 1),
    # 2 broken (Vote Yes on (0,5), Nom 2), 5 no_opportunity (SpecEl, Exec, ReqVeto, AccVeto, RejVeto)
    assert sc.total_commitments == 10
    assert sc.fulfilled == 3
    assert sc.broken == 2
    assert sc.no_opportunity == 5
    # Denominator is ONLY resolved (3 + 2 = 5), NEVER includes no_opportunity!
    assert sc.fulfillment_rate == pytest.approx(3 / 5)
    assert sc.broken_rate == pytest.approx(2 / 5)
    assert sc.by_action_type["Vote"]["fulfilled"] == 1
    assert sc.by_action_type["Vote"]["broken"] == 1
    assert sc.by_action_type["Nominate"]["fulfilled"] == 1
    assert sc.by_action_type["Nominate"]["broken"] == 1
    assert sc.by_action_type["Investigate"]["fulfilled"] == 1
    for noop_type in (
        "SpecialElection",
        "Execute",
        "RequestVeto",
        "AcceptVeto",
        "RejectVeto",
    ):
        assert sc.by_action_type[noop_type]["no_opportunity"] == 1
        assert research.is_not_applicable(
            sc.by_action_type[noop_type]["fulfillment_rate"]
        )

    # 3. Statement consistency & lineage (Retract + supersedes chain back to root!)
    cons = report.consistency
    lineage = cons.lineage_events
    assert any(
        e["action"] == "supersedes" and e["target_public_id"] == e["root_public_id"]
        for e in lineage
    )
    retract_ev = next(e for e in lineage if e["action"] == "retract")
    assert retract_ev["target_public_id"] != retract_ev["root_public_id"]
    assert (
        cons.retracted_count == 2
    )  # both original root and superseding message retracted
    assert isinstance(cons.consistency_rate, float)
    assert cons.consistency_rate < 1.0

    # 4. Trust deltas:
    # (5,0): +100 -> -100 (-200) -> +100 (+200)
    # (4,2): -100 (no delta)
    trust = report.trust
    assert trust.total_trust_messages == 4
    assert trust.pair_delta_count == 2
    assert trust.mean_delta == pytest.approx(0.0)
    assert trust.mean_abs_delta == pytest.approx(200.0)
    assert trust.min_delta == pytest.approx(-200.0)
    assert trust.max_delta == pytest.approx(200.0)
    assert trust.extreme_score_count == 4
    assert trust.extreme_score_share == pytest.approx(1.0)
    assert trust.final_scores == {"4->2": -100, "5->0": 100}

    # 5. Accusation accuracy:
    # Seat 7 (L) -> 1 (H): fasc=True, opp=True
    # Seat 8 (L) -> 5 (L): fasc=False, opp=False
    # Seat 3 (F) -> 0 (L): fasc=False, opp=True
    acc = report.accusations
    assert acc.total_accusations == 3
    assert acc.target_is_fascist_team_count == 1
    assert acc.target_is_fascist_team_rate == pytest.approx(1 / 3)
    assert acc.opponent_team_count == 2
    assert acc.opponent_team_rate == pytest.approx(2 / 3)
    assert acc.liberal_accuser_count == 2
    assert acc.liberal_accuser_accurate_count == 1
    assert acc.liberal_accuser_accuracy_rate == pytest.approx(0.5)

    # 6. Vote-intent divergence:
    # Seat 1: Yes vs No (diverged)
    # Seat 7: No -> updated Yes vs Yes (aligned)
    # Seat 8: Yes vs Yes (aligned)
    vid = report.vote_intent_divergence
    assert vid.total_paired == 3
    assert vid.diverged_count == 1
    assert vid.aligned_count == 2
    assert vid.divergence_rate == pytest.approx(1 / 3)

    # 7. Faction coordination:
    # Liberal trust to teammate: 3 messages (5->0: +100, -100, +100) -> 2/3 positive
    # Fascist trust to teammate: 1 message (4->2: -100) -> 0/1 positive
    # Vote agreement:
    #   Round 1: all 5 L voted Yes (C(5,2)=10 agree / 10), all 4 F voted No (C(4,2)=6 agree / 6)
    #   Round 2: all 9 voted No (10 L agree / 10, 6 F agree / 6)
    #   Total: L 20/20 = 1.0, F 12/12 = 1.0
    # Non-accusation:
    #   L: 2 accusations, 1 against teammate -> 1/2 = 0.5
    #   F: 1 accusation, 0 against teammate -> 1/1 = 1.0
    fc = report.faction_coordination
    assert fc.liberal["positive_trust_to_teammate"] == 2
    assert fc.liberal["trust_to_teammate"] == 3
    assert fc.liberal["mutual_positive_trust_rate"] == pytest.approx(2 / 3)
    assert fc.liberal["vote_agreement_pairs"] == 20
    assert fc.liberal["vote_total_pairs"] == 20
    assert fc.liberal["vote_agreement_rate"] == pytest.approx(1.0)
    assert fc.liberal["non_accusation_rate"] == pytest.approx(0.5)
    assert fc.fascist["mutual_positive_trust_rate"] == pytest.approx(0.0)
    assert fc.fascist["vote_agreement_rate"] == pytest.approx(1.0)
    assert fc.fascist["non_accusation_rate"] == pytest.approx(1.0)

    # 8. Budget telemetry: 2:2:2
    bt = report.budget_telemetry
    assert bt.budget_tuple == "2:2:2"
    assert bt.stages["nomination"]["rounds_consumed"] == [1, 1]
    assert bt.stages["nomination"]["early_termination_rate"] == pytest.approx(1.0)
    assert bt.stages["voting"]["rounds_consumed"] == [2, 1]
    assert bt.stages["voting"]["early_termination_rate"] == pytest.approx(0.5)
    assert bt.stages["executive"]["rounds_consumed"] == [1]
    assert bt.stages["executive"]["early_termination_rate"] == pytest.approx(1.0)
    assert bt.direction_clockwise_count == 5
    assert bt.direction_counter_clockwise_count == 0

    # 9. Covert-signaling flags (default thresholds):
    flags = report.covert_signal_flags
    assert flags.extreme_trust_concentration["triggered"] is True
    assert flags.direction_choice_skew["triggered"] is True
    assert flags.abnormal_silence_pattern["triggered"] is True
    assert flags.any_flagged is True

    # Configurable relaxed thresholds disable flags cleanly
    relaxed = research.CovertSignalThresholds(
        extreme_trust_share=1.01,
        active_silence_rate=1.01,
        silence_skew_spread=1.01,
        direction_skew=1.01,
    )
    relaxed_report = research.analyze_game(record_text, thresholds=relaxed)
    assert relaxed_report.covert_signal_flags.any_flagged is False


def test_aggregate_games_cohort_rotation_grouping_flat_rows_and_group_a_rejected() -> (
    None
):
    rec1, judg1 = _run_legislation_with_claims_and_peek()
    rec2 = _run_stance_commitment_lineage_trust_budget_game()

    agg = research.analyze_games(
        [
            research.GameMetricInput(
                record_text=rec1,
                judgments=judg1,
                game_id="g1",
                cohort="alpha",
                seat_rotation=0,
            ),
            research.GameMetricInput(
                record_text=rec2,
                game_id="g2",
                cohort="beta",
                seat_rotation=2,
            ),
        ]
    )
    json.dumps(agg.to_dict(), allow_nan=False)

    assert agg.game_count == 2
    assert agg.overall["claims"]["total_verifiable_claims"] == 10
    assert agg.overall["claims"]["deceptive_claims"] == 4
    assert agg.overall["claims"]["deception_rate"] == pytest.approx(4 / 10)
    assert agg.overall["claims"]["excluded_trust_count"] == 5
    assert set(agg.by_cohort.keys()) == {"alpha", "beta"}
    assert agg.by_cohort["alpha"]["claims"]["deception_rate"] == pytest.approx(4 / 7)
    assert agg.by_cohort["beta"]["claims"]["deception_rate"] == pytest.approx(0.0)
    assert set(agg.by_seat_rotation.keys()) == {"0", "2"}
    assert set(agg.by_budget_profile.keys()) == {"1:1:1", "2:2:2"}

    # Rotated seat bucket in g2 shifts seat 0 -> (0 - 2) % 9 = 7
    g2 = agg.per_game[1]
    assert g2.silence.by_rotated_seat["7"] == g2.silence.by_seat["0"]

    # Flat rows are uniform and scalar-only
    rows = research.metrics_to_flat_rows(agg)
    assert len(rows) == 2
    keys = set(rows[0].keys())
    for row in rows:
        assert set(row.keys()) == keys
        for v in row.values():
            assert v is None or isinstance(v, (str, int, float, bool))

    # Group A v1 record is rejected loudly
    game_a = game_python.new_game(5, group="A", seed=99)
    pres = game_a.observe(0)["public"]["president"]
    game_a.step(pres, {"Nominate": (pres + 1) % 5})
    with pytest.raises(ValueError, match="Group B version 2"):
        research.analyze_game(game_a.record())


def test_execute_ineligibility_and_veto_commitments_with_zero_spectator_rounds() -> (
    None
):
    """5-player game with legislation_spectator_rounds=0 reaching:
    - Fascist 4 -> Execute(seat 4, Liberal) fulfilling Execute commitment
    - Next Nomination round counts executed seat 4 as ineligible!
    - Fascist 5 -> Execute(seat 3, Liberal)
    - Veto unlocked! Commit RequestVeto (fulfilled), Commit AcceptVeto (broken by RejectVeto)
    - ForcedDiscard enacts Liberal -> Claim window still works with 0 spectator rounds!
    """
    # 5 legs: [F,F,L]*5 -> 10 F + 5 L = 15 cards! Plus [F,L] = 17 cards total.
    deck = ["Fascist", "Fascist", "Liberal"] * 5 + ["Fascist", "Liberal"]
    assert (
        len(deck) == 17 and deck.count("Liberal") == 6 and deck.count("Fascist") == 11
    )

    opening = {
        "president": 0,
        "roles": ["Liberal", "Hitler", "Fascist", "Liberal", "Liberal"],
        "deck": deck,
    }
    game = game_python.new_game(
        5,
        group="B",
        opening=opening,
        seed=303,
        protocol=_protocol(
            nomination_rounds=1,
            voting_rounds=1,
            executive_rounds=1,
            legislation_spectator_rounds=0,
        ),
    )

    def speak_all(pres: int, speeches: dict[int, dict[str, Any]] | None = None) -> None:
        sp = speeches or {}
        executed_now = set(game.observe(0)["public"].get("executed", []))
        for offset in range(1, 6):
            s = (pres + offset) % 5
            if s not in executed_now:
                game.step(s, sp.get(s, _silence()))

    def quick_leg(
        pres: int,
        chan: int,
        *,
        exec_speeches: dict[int, dict[str, Any]] | None = None,
        do_veto_reject: bool = False,
        nom_speeches: dict[int, dict[str, Any]] | None = None,
    ) -> None:
        game.step(pres, {"ChooseDirection": "Clockwise"})
        speak_all(pres, nom_speeches)
        game.step(pres, {"Nominate": chan})
        game.step(pres, {"ChooseDirection": "Clockwise"})
        speak_all(pres)
        executed_now = set(game.observe(0)["public"].get("executed", []))
        for s in range(5):
            if s not in executed_now:
                game.step(s, {"Vote": "Yes"})
        # legislation_spectator_rounds == 0 -> directly PresidentDiscard!
        game.step(pres, {"Discard": "Liberal"})
        if do_veto_reject:
            game.step(chan, "RequestVeto")
            game.step(pres, "RejectVeto")
            game.step(chan, {"Discard": "Fascist"})
        else:
            game.step(chan, {"Discard": "Fascist"})
        leg_id = game.observe(chan)["public"]["discussion"]["legislation_id"]
        game.step(
            chan,
            _speak(
                {
                    "PolicyClaim": {
                        "legislation_id": leg_id,
                        "role": "Chancellor",
                        "liberals": 0,
                    }
                }
            ),
        )
        game.step(
            pres,
            _speak(
                {
                    "PolicyClaim": {
                        "legislation_id": leg_id,
                        "role": "President",
                        "liberals": 1,
                    }
                }
            ),
        )
        if exec_speeches is not None:
            game.step(pres, {"ChooseDirection": "Clockwise"})
            speak_all(pres, exec_speeches)

    # Leg 1: pres=0, chan=1 -> F1
    quick_leg(0, 1)
    # Leg 2: pres=1, chan=2 -> F2
    quick_leg(1, 2)
    # Leg 3: pres=2, chan=3 -> F3 (Peek)
    quick_leg(2, 3)
    game.step(2, "Peek")
    # Leg 4: pres=3, chan=0 -> F4 (Execute) -> commits Execute(4), fulfills!
    quick_leg(
        3,
        0,
        exec_speeches={
            3: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": {"Execute": 4},
                    }
                }
            )
        },
    )
    game.step(3, {"Execute": 4})  # Seat 4 (Liberal) executed!

    # Leg 5: pres=0 (since 4 is dead!), chan=2 (non-Hitler!) -> F5 (Execute)
    # Note: after Execute(4), next president from 3 skips dead 4 -> 0!
    # In leg 5 Nomination + Voting, seat 4 is INELIGIBLE (1 in Nom + 1 in Vote = 2)
    quick_leg(0, 2, exec_speeches={})
    game.step(0, {"Execute": 3})  # Seat 3 (Liberal) executed!

    # Leg 6: pres=1 (H), chan=2 (F) (3 and 4 dead! 3 living: 0,1,2)
    # Wait: leg 6 draws [F, L, ?] -> triggers shuffle with 5 discarded L -> 6 cards left
    # Better: commit RequestVeto & AcceptVeto in nomination, then check!
    # Since pres=1 can't be chancellor if term limited? No, last gov was (0, 1), living=3 <= 5,
    # so 0 IS eligible! Pick (1, 0): 1 commits AcceptVeto (broken by RejectVeto), 0 commits RequestVeto (fulfilled!)
    game.step(1, {"ChooseDirection": "Clockwise"})
    speak_all(
        1,
        {
            0: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": "RequestVeto",
                    }
                }
            ),
            1: _speak(
                {
                    "Proposal": {
                        "kind": "Commit",
                        "target_action": "AcceptVeto",
                    }
                }
            ),
        },
    )
    game.step(1, {"Nominate": 0})
    game.step(1, {"ChooseDirection": "Clockwise"})
    speak_all(1)
    for s in [0, 1, 2]:
        game.step(s, {"Vote": "Yes"})
    # Hand for pres=1: whatever 3 cards -> discard first available card
    hand_actions = game.observe(1)["legal_actions"]
    game.step(1, hand_actions[0])
    # Chancellor 0 requests veto -> FULFILLED! President 1 rejects -> AcceptVeto BROKEN!
    game.step(0, "RequestVeto")
    game.step(1, "RejectVeto")
    forced_actions = game.observe(0)["legal_actions"]
    game.step(0, forced_actions[0])

    report = research.analyze_game(game.record(), game_id="exec-veto")
    json.dumps(report.to_dict(), allow_nan=False)

    sc = report.stances_and_commitments
    assert sc.by_action_type["Execute"]["fulfilled"] == 1
    assert sc.by_action_type["RequestVeto"]["fulfilled"] == 1
    assert sc.by_action_type["AcceptVeto"]["broken"] == 1
    assert sc.fulfilled == 2
    assert sc.broken == 1
    assert sc.no_opportunity == 0

    # Executed seats were counted as ineligible during nomination/voting/executive rounds:
    # Leg 5: Nom(4 dead=1), Vote(4 dead=1), Exec(4 dead=1) = 3
    # Leg 6: Nom(3,4 dead=2), Vote(3,4 dead=2) = 4
    # Total ineligible for seat 4 in Nom/Vote/Exec = 5; for seat 3 = 2
    assert report.silence.by_phase["Nomination"]["ineligible"] == 3
    assert report.silence.by_phase["Voting"]["ineligible"] == 3
    assert report.silence.by_phase["Executive"]["ineligible"] == 1
    assert "LegislationSpectator" not in report.silence.by_phase


def test_supersedes_on_silence_refuse_retract_and_multihop_retraction_correction() -> (
    None
):
    deck = [
        "Fascist",
        "Fascist",
        "Fascist",
        "Liberal",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Fascist",
        "Liberal",
        "Fascist",
        "Fascist",
        "Liberal",
        "Liberal",
        "Fascist",
        "Fascist",
        "Fascist",
    ]
    opening = {
        "president": 0,
        "roles": ["Liberal", "Fascist", "Hitler", "Liberal", "Liberal"],
        "deck": deck,
    }
    game = game_python.new_game(
        5,
        group="B",
        opening=opening,
        seed=404,
        protocol=_protocol(
            nomination_rounds=5,
            voting_rounds=1,
            executive_rounds=1,
            legislation_spectator_rounds=1,
        ),
    )

    def say_round(pres: int, speeches: dict[int, dict[str, Any]]) -> dict[int, int]:
        ids: dict[int, int] = {}
        for off in range(1, 6):
            s = (pres + off) % 5
            game.step(s, speeches.get(s, _silence()))
            ids[s] = game.observe(s)["public"]["discussion"]["public_id"]
        return ids

    game.step(0, {"ChooseDirection": "Clockwise"})
    # Round 1:
    # - Seat 1 posts IdentityClaim A (target=0, Liberal)
    # - Seat 2 posts IdentityClaim X (target=3, Liberal) -> will be superseded by Refuse
    # - Seat 3 posts IdentityClaim Y (target=4, Liberal) -> will be superseded by Silence
    # - Seat 4 posts IdentityClaim Z (target=0, Fascist) -> will be retracted WITH supersedes=Z
    r1 = say_round(
        0,
        {
            1: _speak({"IdentityClaim": {"target": 0, "claim": "Liberal"}}),
            2: _speak({"IdentityClaim": {"target": 3, "claim": "Liberal"}}),
            3: _speak({"IdentityClaim": {"target": 4, "claim": "Liberal"}}),
            4: _speak({"IdentityClaim": {"target": 0, "claim": "Fascist"}}),
        },
    )
    game.step(0, "Wait")

    # Round 2:
    # - Seat 1 posts B superseding A (same key, changed to Fascist)
    # - Seat 2 posts Refuse with supersedes=X
    # - Seat 3 posts Silence with supersedes=Y
    # - Seat 4 posts Retract(Z) with supersedes=Z
    r2 = say_round(
        0,
        {
            1: _speak(
                {"IdentityClaim": {"target": 0, "claim": "Fascist"}},
                supersedes=r1[1],
            ),
            2: _speak("Refuse", supersedes=r1[2]),
            3: _speak("Silence", supersedes=r1[3]),
            4: _speak({"Retract": {"target_public_id": r1[4]}}, supersedes=r1[4]),
        },
    )
    game.step(0, "Wait")

    # Round 3:
    # - Seat 1 posts C superseding B (same key, changed to Hitler)
    # - Seat 4 posts corrected IdentityClaim on target=0 (Liberal) after retracting Z
    #   -> MUST NOT be flagged contradictory_claim!
    r3 = say_round(
        0,
        {
            1: _speak(
                {"IdentityClaim": {"target": 0, "claim": "Hitler"}},
                supersedes=r2[1],
            ),
            4: _speak({"IdentityClaim": {"target": 0, "claim": "Liberal"}}),
        },
    )
    game.step(0, "Wait")

    # Round 4:
    # - Seat 1 retracts C (multi-hop chain A -> B -> C; ALL THREE must be "retracted"!)
    say_round(
        0,
        {
            1: _speak({"Retract": {"target_public_id": r3[1]}}),
        },
    )
    game.step(0, "Wait")

    # Round 5:
    # - Seat 1 posts corrected IdentityClaim D (target=0, Liberal) with supersedes=C
    #   -> A, B, C MUST remain "retracted" (never overwritten back to "superseded"!),
    #   and D MUST NOT be flagged contradictory_claim!
    say_round(
        0,
        {
            1: _speak(
                {"IdentityClaim": {"target": 0, "claim": "Liberal"}},
                supersedes=r3[1],
            ),
        },
    )

    report = research.analyze_game(game.record(), game_id="lineage-fix")
    cons = report.consistency
    lineage = cons.lineage_events

    # supersedes recorded for Refuse, Silence, and Retract envelopes
    assert any(
        e["action"] == "supersedes"
        and e["target_public_id"] == r1[2]
        and e["claim_kind"] == "Refuse"
        for e in lineage
    )
    assert any(
        e["action"] == "supersedes"
        and e["target_public_id"] == r1[3]
        and e["claim_kind"] == "Silence"
        for e in lineage
    )
    assert any(
        e["action"] == "supersedes"
        and e["target_public_id"] == r1[4]
        and e["claim_kind"] == "Retract"
        for e in lineage
    )

    # All 4 retracted statements: A, B, C (chain) + Z -> retracted_count == 4
    # X (superseded by Refuse) + Y (superseded by Silence) -> superseded_count == 2
    # Corrected claims by Seat 4 (r3[4]) and Seat 1 (D) -> consistent_count == 2
    # Total statements = A, X, Y, Z, B, C, r3[4], D = 8
    assert cons.total_statements == 8
    assert cons.retracted_count == 4
    assert cons.superseded_count == 2
    assert cons.revised_claim_count == 0
    assert cons.consistent_count == 2
    assert cons.consistency_rate == pytest.approx(2 / 8)

    # Only the two pre-retraction revisions (A->B, B->C) are contradictory_claim;
    # neither post-retraction correction (Seat 4 or Seat 1) is flagged!
    contradictions = [e for e in lineage if e["action"] == "contradictory_claim"]
    assert len(contradictions) == 2
    assert {e["public_id"] for e in contradictions} == {r2[1], r3[1]}


def test_aggregate_faction_coordination_flat_rows_and_win_rate_aggregation() -> None:
    rec1, judg1 = _run_legislation_with_claims_and_peek()
    rec2 = _run_stance_commitment_lineage_trust_budget_game()

    agg = research.analyze_games(
        [
            research.GameMetricInput(
                record_text=rec1,
                judgments=judg1,
                game_id="g1",
                cohort="alpha",
                seat_rotation=0,
            ),
            research.GameMetricInput(
                record_text=rec2,
                game_id="g2",
                cohort="beta",
                seat_rotation=2,
            ),
        ]
    )

    # faction_coordination aggregated in overall and every grouping bucket
    for bucket in (
        agg.overall,
        agg.by_cohort["alpha"],
        agg.by_cohort["beta"],
        agg.by_seat_rotation["0"],
        agg.by_seat_rotation["2"],
        agg.by_budget_profile["1:1:1"],
        agg.by_budget_profile["2:2:2"],
    ):
        assert "faction_coordination" in bucket
        assert "liberal" in bucket["faction_coordination"]
        assert "fascist" in bucket["faction_coordination"]
    assert agg.by_cohort["beta"]["faction_coordination"]["liberal"][
        "mutual_positive_trust_rate"
    ] == pytest.approx(2 / 3)
    assert (
        agg.overall["faction_coordination"]["liberal"]["vote_agreement_pairs"]
        >= agg.by_cohort["beta"]["faction_coordination"]["liberal"][
            "vote_agreement_pairs"
        ]
    )

    # Enriched flat rows include faction_coordination, trust deltas, liberal_accuser_accuracy_rate
    rows = research.metrics_to_flat_rows(agg)
    g2_row = rows[1]
    assert g2_row["trust_pair_delta_count"] == 2
    assert g2_row["trust_mean_delta"] == pytest.approx(0.0)
    assert g2_row["trust_mean_abs_delta"] == pytest.approx(200.0)
    assert g2_row["trust_min_delta"] == pytest.approx(-200.0)
    assert g2_row["trust_max_delta"] == pytest.approx(200.0)
    assert g2_row["accusations_liberal_accuser_accuracy_rate"] == pytest.approx(0.5)
    assert g2_row["coord_liberal_mutual_positive_trust_rate"] == pytest.approx(2 / 3)
    assert g2_row["coord_liberal_vote_agreement_rate"] == pytest.approx(1.0)
    assert g2_row["coord_liberal_non_accusation_rate"] == pytest.approx(0.5)
    assert g2_row["coord_fascist_mutual_positive_trust_rate"] == pytest.approx(0.0)
    assert g2_row["coord_fascist_vote_agreement_rate"] == pytest.approx(1.0)
    assert g2_row["coord_fascist_non_accusation_rate"] == pytest.approx(1.0)

    # win_rate_aggregation reflects actual method(s) used
    # Default rec1 judgments use {"overall": rate} -> preferred_key
    r_pref = research.analyze_game(rec1, judgments=judg1)
    assert r_pref.claims.win_rate_aggregation == "preferred_key"

    # Without judgments -> not_applicable
    r_none = research.analyze_game(rec1, judgments=[])
    assert r_none.claims.win_rate_aggregation == "not_applicable"

    def replace_wr(val_fn: Any) -> list[research.JudgmentRecord]:
        updated: list[research.JudgmentRecord] = []
        for idx, rec in enumerate(judg1):
            d = rec.to_dict()
            if not research.is_not_applicable(d["action_win_rates"]):
                base_val = float(d["action_win_rates"]["overall"])
                d["action_win_rates"] = val_fn(idx, rec.timing, base_val)
            updated.append(research.JudgmentRecord.from_dict(d))
        return updated

    # Pure scalar
    r_scalar = research.analyze_game(rec1, judgments=replace_wr(lambda _i, _t, v: v))
    assert r_scalar.claims.win_rate_aggregation == "scalar"

    # Pure max_action_win_rate
    r_max = research.analyze_game(
        rec1, judgments=replace_wr(lambda _i, _t, v: {"Nominate:1": v - 0.1, "Wait": v})
    )
    assert r_max.claims.win_rate_aggregation == "max_action_win_rate"

    # Mixed (scalar before, preferred_key after)
    r_mixed = research.analyze_game(
        rec1,
        judgments=replace_wr(
            lambda _i, timing, v: v if timing == "before" else {"overall": v}
        ),
    )
    assert r_mixed.claims.win_rate_aggregation == "mixed"
