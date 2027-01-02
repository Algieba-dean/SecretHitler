mod common;
use common::*;
use game_core::{
    Action::*,
    Ballot::*,
    Policy::{Fascist as F, Liberal as L},
    *,
};

fn step(g: &mut Game, seat: Seat, action: Action) -> Observation {
    let view = g.step(seat, action).unwrap();
    assert_conserved(g);
    view
}

fn elect(g: &mut Game, vote: Ballot) -> Government {
    let president = g.observe(Seat(0)).unwrap().public.president;
    let chancellor = g
        .legal_actions(president)
        .unwrap()
        .into_iter()
        .find_map(|a| match a {
            Nominate(s) if s != Seat(0) => Some(s),
            _ => None,
        })
        .unwrap();
    election(g, president.0, chancellor.0, vote);
    Government {
        president,
        chancellor,
    }
}

fn five_red(n: u8, tail: [Policy; 8]) -> Game {
    let mut config = setup(n);
    config.opening.as_mut().unwrap().deck = [L, F, F, L, F, F, F, F, F]
        .into_iter()
        .chain(tail)
        .collect();
    let mut g = new_game(config).unwrap();
    for _ in 0..2 {
        let gov = elect(&mut g, Yes);
        step(&mut g, gov.president, Discard(L));
        let result = step(&mut g, gov.chancellor, Discard(F));
        if result.public.phase == Phase::Executive(Power::Investigate) {
            let target = g.legal_actions(gov.president).unwrap()[0];
            step(&mut g, gov.president, target);
        }
    }
    for _ in 0..9 {
        elect(&mut g, No);
    }
    g
}

#[test]
fn chaos_unlocks_one_request_and_rejection_forces_enactment() {
    for n in 5..=10 {
        let mut g = five_red(n, [F, F, L, F, F, L, L, L]);
        let Government {
            president: p,
            chancellor: c,
        } = elect(&mut g, Yes);
        step(&mut g, p, Discard(F));
        assert_eq!(
            g.legal_actions(c).unwrap(),
            [Discard(L), Discard(F), RequestVeto]
        );
        let request = step(&mut g, c, RequestVeto);
        assert_eq!(request.public.phase, Phase::VetoResponse);
        assert_eq!(request.hand, [L, F]);
        for s in (0..n).map(Seat) {
            assert_eq!(
                g.legal_actions(s).unwrap(),
                if s == p {
                    vec![AcceptVeto, RejectVeto]
                } else {
                    vec![]
                }
            );
            assert_eq!(g.observe(s).unwrap().hand.is_empty(), s != c);
        }
        let reply = step(&mut g, p, RejectVeto);
        assert!(reply.hand.is_empty());
        assert!(
            reply
                .history
                .ends_with(&[Event::VetoRequested, Event::VetoRejected])
        );
        assert_eq!(g.legal_actions(c).unwrap(), [Discard(L), Discard(F)]);
        assert_eq!(g.step(c, RequestVeto), Err(Error::IllegalAction));
        let next = step(&mut g, c, Discard(F));
        assert_eq!(next.public.liberal, 1);
        let gov = elect(&mut g, Yes);
        step(&mut g, gov.president, Discard(F));
        assert!(
            g.legal_actions(gov.chancellor)
                .unwrap()
                .contains(&RequestVeto)
        );
    }
}

fn request(g: &mut Game) -> Government {
    let gov = elect(g, Yes);
    step(g, gov.president, Discard(F));
    step(g, gov.chancellor, RequestVeto);
    gov
}

fn first_veto(n: u8, tail: [Policy; 8]) -> Game {
    let mut g = five_red(n, tail);
    let gov = request(&mut g);
    let next = step(&mut g, gov.president, AcceptVeto);
    assert_eq!(next.public.tracker, 1);
    assert_eq!(next.public.last_government, Some(gov));
    assert_eq!(next.public.phase, Phase::Nomination);
    assert_eq!(g.policies().draw, tail[3..]);
    assert!(g.policies().hand.is_empty());
    assert_eq!(g.policies().discarded.len(), 7);
    g
}

#[test]
fn agreement_preserves_terms_and_replenishes_short_deck_below_three_failures() {
    for n in 5..=10 {
        let mut g = first_veto(n, [F, F, L, L, F, F, L, L]);
        elect(&mut g, No);
        elect(&mut g, No);
        let gov = request(&mut g);
        let order = vec![F, F, F, F, F, F, L, L, L, L, L];
        let next = g
            .step_with_shuffle(gov.president, AcceptVeto, order.clone())
            .unwrap();
        assert_eq!(g.policies().draw, order);
        assert!(g.policies().discarded.is_empty());
        assert_eq!(next.public.tracker, 1);
        assert_eq!(next.public.last_government, Some(gov));
        assert!(next.history.ends_with(&[
            Event::VetoRequested,
            Event::VetoAccepted,
            Event::Shuffled
        ]));
        assert_conserved(&g);
    }
}

#[test]
fn third_failure_flips_original_top_unless_draw_is_empty() {
    for n in 5..=10 {
        for (tail, failures, order, blue) in [
            (
                [F, F, L, F, F, L, L, L],
                1,
                vec![F, F, F, F, F, F, L, L, L, L, L],
                1,
            ),
            (
                [F, F, L, L, F, F, L, L],
                4,
                vec![F, F, F, F, F, F, L, L, L, L],
                2,
            ),
            (
                [F, F, L, L, L, F, F, L],
                7,
                vec![L, F, F, F, F, F, F, L, L, L],
                3,
            ),
        ] {
            let mut g = first_veto(n, tail);
            for _ in 0..failures {
                elect(&mut g, No);
            }
            let gov = request(&mut g);
            let before = g.observe(gov.president).unwrap();
            assert_eq!(before.public.tracker, 2);
            assert_eq!(
                g.step_with_shuffle(gov.president, AcceptVeto, vec![L]),
                Err(Error::Shuffle)
            );
            assert_eq!(g.observe(gov.president).unwrap(), before);
            let next = g
                .step_with_shuffle(gov.president, AcceptVeto, order.clone())
                .unwrap();
            assert_eq!(next.public.tracker, 0);
            assert_eq!(next.public.last_government, None);
            assert_eq!(next.public.liberal, blue);
            assert_eq!(next.public.phase, Phase::Nomination);
            if failures == 7 {
                assert!(next.history.ends_with(&[
                    Event::VetoAccepted,
                    Event::Shuffled,
                    Event::Enacted(L)
                ]));
                assert_eq!(g.policies().draw, order[1..]);
            } else {
                assert!(next.history.ends_with(&[
                    Event::VetoAccepted,
                    Event::Enacted(L),
                    Event::Shuffled
                ]));
                assert_eq!(g.policies().draw, order);
            }
            assert_eq!(g.shuffles(), [order]);
            let snapshot = g.snapshot();
            let wire = serde_json::to_vec(&snapshot).unwrap();
            let restored: Snapshot = serde_json::from_slice(&wire).unwrap();
            assert_eq!(restored, snapshot);
            assert_conserved(&g);
        }
    }
}

#[test]
fn fourth_red_does_not_authorize_request_before_fifth_is_enacted() {
    for n in 5..=10 {
        let mut config = setup(n);
        config.opening.as_mut().unwrap().deck.rotate_left(6);
        let mut g = new_game(config).unwrap();
        for _ in 0..12 {
            elect(&mut g, No);
        }
        let gov = elect(&mut g, Yes);
        step(&mut g, gov.president, Discard(F));
        let before = g.snapshot();
        assert_eq!(
            g.step(gov.chancellor, RequestVeto),
            Err(Error::IllegalAction)
        );
        assert_eq!(before, g.snapshot());
        let next = step(&mut g, gov.chancellor, Discard(F));
        assert_eq!(next.public.fascist, 5);
        assert_eq!(next.public.phase, Phase::Executive(Power::Execute));
    }
}

#[test]
fn hidden_discards_are_indistinguishable_and_sixth_red_stops_before_shuffle() {
    for n in 5..=10 {
        let mut a = first_veto(n, [F, L, L, F, F, L, F, L]);
        let mut b = first_veto(n, [F, L, L, F, L, L, F, F]);
        elect(&mut a, No);
        elect(&mut b, No);
        let gov = request(&mut a);
        assert_eq!(request(&mut b), gov);
        let observer = (0..n)
            .map(Seat)
            .find(|&s| s != gov.president && s != gov.chancellor)
            .unwrap();
        assert_ne!(
            a.observe(gov.chancellor).unwrap().hand,
            b.observe(gov.chancellor).unwrap().hand
        );
        assert_eq!(a.observe(observer), b.observe(observer));
        for g in [&mut a, &mut b] {
            let next = step(g, gov.president, AcceptVeto);
            assert_eq!(next.public.outcome.unwrap().reason, Reason::SixFascist);
            assert!(g.shuffles().is_empty());
        }
        assert_eq!(a.observe(observer), b.observe(observer));
    }
}
