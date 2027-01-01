mod common;
use Action::Discard;
use Ballot::Yes;
use Policy::{Fascist as F, Liberal as L};
use common::*;
use game_core::*;

#[test]
fn president_draws_privately_and_passes_an_unordered_pair() {
    let mut cfg = setup(7);
    cfg.opening.as_mut().unwrap().deck.swap(0, 6);
    let mut g = new_game(cfg).unwrap();
    election(&mut g, 6, 1, Yes);
    assert_eq!(g.observe(Seat(6)).unwrap().hand, [F, L, L]);
    assert_eq!(g.legal_actions(Seat(6)).unwrap(), [Discard(L), Discard(F)]);
    for i in 0..6 {
        assert!(g.observe(Seat(i)).unwrap().hand.is_empty());
        assert_eq!(g.step(Seat(i), Discard(L)), Err(Error::IllegalAction));
    }
    let view = g.step(Seat(6), Discard(L)).unwrap();
    assert!(view.hand.is_empty());
    assert!(
        view.history
            .ends_with(&[Event::Hand(vec![F, L, L]), Event::Discarded(L)])
    );
    assert_eq!(view.public.phase, Phase::ChancellorDiscard);
    assert_eq!(g.observe(Seat(1)).unwrap().hand, [L, F]);
    for i in [0, 2, 3, 4, 5] {
        assert!(g.observe(Seat(i)).unwrap().hand.is_empty());
        assert!(matches!(
            g.observe(Seat(i)).unwrap().history.last(),
            Some(Event::Revealed { .. })
        ));
    }
}

#[test]
fn enactment_resets_tracker_and_two_losses_preserve_term_limits() {
    for n in 5..=10 {
        let mut g = new_game(setup(n)).unwrap();
        election(&mut g, n - 1, 2, Ballot::No);
        election(&mut g, 0, 1, Yes);
        assert_eq!(g.legal_actions(Seat(0)).unwrap(), [Discard(L)]);
        assert_eq!(g.step(Seat(0), Discard(F)), Err(Error::IllegalAction));
        g.step(Seat(0), Discard(L)).unwrap();
        assert_eq!(g.legal_actions(Seat(1)).unwrap(), [Discard(L)]);
        let view = g.step(Seat(1), Discard(L)).unwrap();
        assert!(view.history.ends_with(&[
            Event::Hand(vec![L, L]),
            Event::Discarded(L),
            Event::Enacted(L)
        ]));
        assert_eq!(view.public.liberal, 1);
        assert_eq!(view.public.tracker, 0);
        assert_eq!(g.policies().discarded, [L, L]);
        assert!(g.policies().hand.is_empty());
        for p in [1, 2] {
            election(&mut g, p, 4, Ballot::No);
        }
        let state = g.observe(Seat(3)).unwrap().public;
        assert_eq!(state.tracker, 2);
        assert_eq!(
            state.last_government,
            Some(Government {
                president: Seat(0),
                chancellor: Seat(1)
            })
        );
        let actions = g.legal_actions(Seat(3)).unwrap();
        assert_eq!(actions.contains(&Action::Nominate(Seat(0))), n == 5);
        assert!(!actions.contains(&Action::Nominate(Seat(1))));
        assert!(actions.contains(&Action::Nominate(Seat(2))));
        assert!(actions.contains(&Action::Nominate(Seat(4))));
    }
}

fn fifth_hand(n: u8, blue: bool) -> Game {
    let mut cfg = setup(n);
    cfg.opening.as_mut().unwrap().deck = if blue {
        vec![L, F, F, L, F, F, L, F, F, L, F, F, L, F, F, L, F]
    } else {
        vec![L, F, F, L, F, F, L, F, F, L, F, F, F, F, F, L, L]
    };
    let mut g = new_game(cfg).unwrap();
    for (p, c) in [(n - 1, 1), (0, 2), (1, 3), (2, 4)] {
        election(&mut g, p, c, Yes);
        g.step(Seat(p), Discard(F)).unwrap();
        assert_conserved(&g);
        g.step(Seat(c), Discard(F)).unwrap();
        assert_conserved(&g);
        assert!(!g.is_terminal());
    }
    election(&mut g, 3, 0, Yes);
    g.step(Seat(3), Discard(F)).unwrap();
    g
}

#[test]
fn fifth_blue_ends_immediately_without_shuffle_or_duplicate_results() {
    for n in 5..=10 {
        let mut g = fifth_hand(n, true);
        let outcome = Outcome {
            winner: Party::Liberal,
            reason: Reason::FiveLiberal,
        };
        let view = g.step(Seat(0), Discard(F)).unwrap();
        assert!(g.is_terminal());
        assert_eq!(g.outcome(), Some(outcome));
        assert_eq!(view.public.phase, Phase::Terminal);
        assert_eq!(g.policies().draw, [L, F]);
        for i in 0..n {
            let before = g.observe(Seat(i)).unwrap();
            assert!(
                before
                    .history
                    .ends_with(&[Event::Enacted(L), Event::Ended(outcome)])
            );
            assert!(g.legal_actions(Seat(i)).unwrap().is_empty());
            assert_eq!(g.step(Seat(i), Discard(F)), Err(Error::IllegalAction));
            assert_eq!(g.observe(Seat(i)).unwrap(), before);
        }
    }
}

#[test]
fn short_draw_pile_recycles_exactly_the_remaining_cards_and_records_the_order() {
    let mut g = fifth_hand(5, false);
    let before = g.observe(Seat(0)).unwrap();
    assert_eq!(g.policies().draw, [L, L]);
    assert!(g.shuffles().is_empty());
    let order = vec![F, L, F, L, F, F, F, F, F, F, F, F];
    assert_eq!(
        g.step_with_shuffle(Seat(0), Discard(F), vec![F; 12]),
        Err(Error::Shuffle)
    );
    assert_eq!(
        g.step_with_shuffle(Seat(1), Discard(F), order.clone()),
        Err(Error::IllegalAction)
    );
    assert_eq!(g.observe(Seat(0)).unwrap(), before);
    assert!(g.shuffles().is_empty());
    let view = g
        .step_with_shuffle(Seat(0), Discard(F), order.clone())
        .unwrap();
    assert_conserved(&g);
    assert_eq!(g.policies().draw, order);
    assert!(g.policies().discarded.is_empty());
    assert_eq!(g.shuffles(), [order]);
    assert!(
        view.history
            .ends_with(&[Event::Enacted(F), Event::Shuffled])
    );
    election(&mut g, 4, 1, Yes);
    assert_eq!(g.observe(Seat(4)).unwrap().hand, [F, L, F]);
}

#[test]
fn first_executive_power_depends_on_opening_size() {
    for (n, rounds, power) in [
        (5, 3, Power::Peek),
        (6, 3, Power::Peek),
        (7, 2, Power::Investigate),
        (8, 2, Power::Investigate),
        (9, 1, Power::Investigate),
        (10, 1, Power::Investigate),
    ] {
        let mut cfg = setup(n);
        cfg.opening.as_mut().unwrap().deck.reverse();
        cfg.opening.as_mut().unwrap().roles.swap(0, 3);
        let mut g = new_game(cfg).unwrap();
        for (p, c) in [(n - 1, 1), (0, 2), (1, 3)].into_iter().take(rounds) {
            election(&mut g, p, c, Yes);
            g.step(Seat(p), Discard(F)).unwrap();
            assert_conserved(&g);
            let view = g.step(Seat(c), Discard(F)).unwrap();
            assert_conserved(&g);
            assert!(!g.is_terminal());
            assert!(
                !view
                    .history
                    .iter()
                    .any(|e| matches!(e, Event::NotHitler(_)))
            );
        }
        assert_eq!(
            g.observe(Seat(0)).unwrap().public.phase,
            Phase::Executive(power)
        );
    }
}

#[test]
fn different_private_discards_with_same_public_result_are_indistinguishable() {
    let mut cfg = setup(7);
    cfg.opening.as_mut().unwrap().deck.swap(0, 6);
    let mut a = new_game(cfg.clone()).unwrap();
    let mut b = new_game(cfg).unwrap();
    for (g, first, second) in [(&mut a, F, L), (&mut b, L, F)] {
        election(g, 6, 1, Yes);
        g.step(Seat(6), Discard(first)).unwrap();
        assert_conserved(g);
        assert_eq!(g.step(Seat(2), Discard(F)), Err(Error::IllegalAction));
        g.step(Seat(1), Discard(second)).unwrap();
        assert_conserved(g);
    }
    for i in [0, 2, 3, 4, 5] {
        assert_eq!(a.observe(Seat(i)), b.observe(Seat(i)));
        assert_eq!(a.legal_actions(Seat(i)), b.legal_actions(Seat(i)));
    }
    for i in [1, 6] {
        assert_ne!(a.observe(Seat(i)), b.observe(Seat(i)));
    }
}

#[test]
fn illegal_attempts_do_not_advance_the_seeded_shuffle() {
    let mut clean = fifth_hand(5, false);
    let mut trial = fifth_hand(5, false);
    assert_eq!(trial.step(Seat(0), Discard(L)), Err(Error::IllegalAction));
    assert_eq!(
        trial.step_with_shuffle(Seat(0), Discard(F), vec![]),
        Err(Error::Shuffle)
    );
    assert_eq!(
        trial.step(Seat(0), Discard(F)),
        clean.step(Seat(0), Discard(F))
    );
    assert_conserved(&trial);
    assert_eq!(trial.shuffles().len(), 1);
    assert_eq!(trial.shuffles(), clean.shuffles());
    assert_eq!(trial.policies(), clean.policies());
}
