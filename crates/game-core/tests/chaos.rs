mod common;
use Action::{Discard, Nominate, Vote};
use Ballot::{No, Yes};
use Policy::{Fascist as F, Liberal as L};
use common::*;
use game_core::*;

#[test]
fn third_loss_clears_both_term_limits_and_enacts_only_the_top_card() {
    for n in 5..=10 {
        let mut cfg = setup(n);
        cfg.opening.as_mut().unwrap().deck.swap(3, 6);
        let mut g = new_game(cfg).unwrap();
        election(&mut g, n - 1, 0, Yes);
        for seat in [n - 1, 0] {
            g.step(Seat(seat), Discard(L)).unwrap();
            assert_conserved(&g);
        }
        for p in 0..2 {
            election(&mut g, p, 3, No);
            let state = g.observe(Seat(0)).unwrap().public;
            assert_eq!(state.tracker, p + 1);
            assert!(state.term_limited(Seat(0)));
            assert_eq!(g.policies().draw.len(), 14);
        }
        election(&mut g, 2, 3, No);
        let state = g.observe(Seat(0)).unwrap().public;
        assert_eq!(state.last_government, None);
        assert_eq!(state.tracker, 0);
        assert_eq!((state.liberal, state.fascist), (1, 1));
        assert_eq!(state.phase, Phase::Nomination);
        assert_eq!(state.president, Seat(3));
        let actions = g.legal_actions(Seat(3)).unwrap();
        assert!(actions.contains(&Nominate(Seat(0))));
        assert!(actions.contains(&Nominate(Seat(n - 1))));
        assert_eq!(g.policies().draw.len(), 13);
        assert_eq!(g.policies().draw[0], L);
        assert_eq!(g.policies().discarded, [L, L]);
        for i in 0..n {
            assert!(matches!(
                g.observe(Seat(i)).unwrap().history.as_slice(),
                [
                    ..,
                    Event::Revealed { elected: false, .. },
                    Event::Enacted(F)
                ]
            ));
        }
    }
}

#[test]
fn chaos_leaves_three_cards_alone_then_recycles_two_after_the_next_enactment() {
    for n in 5..=10 {
        let mut cfg = setup(n);
        cfg.opening.as_mut().unwrap().deck =
            vec![L, F, F, L, F, F, L, F, F, L, F, F, F, F, F, L, L];
        let mut g = new_game(cfg).unwrap();
        for (p, c) in [(n - 1, 1), (0, 2), (1, 3), (2, 4)] {
            election(&mut g, p, c, Yes);
            for i in [p, c] {
                g.step(Seat(i), Discard(F)).unwrap();
                assert_conserved(&g);
            }
        }
        // Four blue governments leave F F F L L. Two chaos rounds take F F.
        for i in 3..6 {
            election(&mut g, i % n, 1, No);
        }
        for i in 6..9 {
            election(&mut g, i % n, (i + 1) % n, No);
        }
        assert_eq!(g.policies().draw, [F, L, L]);
        assert_eq!(g.policies().discarded, [F; 8]);
        assert!(g.shuffles().is_empty());
        for i in 9..11 {
            election(&mut g, i % n, (i + 1) % n, No);
        }
        g.step(Seat(11 % n), Nominate(Seat(12 % n))).unwrap();
        for i in 1..n {
            g.step(Seat(i), Vote(No)).unwrap();
            assert_conserved(&g);
        }
        let order = vec![L, F, L, F, F, F, F, F, F, F];
        let view = g
            .step_with_shuffle(Seat(0), Vote(No), order.clone())
            .unwrap();
        assert_conserved(&g);
        assert!(
            view.history
                .ends_with(&[Event::Enacted(F), Event::Shuffled])
        );
        assert_eq!(view.public.phase, Phase::Nomination);
        assert_eq!(view.public.president, Seat(12 % n));
        assert_eq!((view.public.liberal, view.public.fascist), (4, 3));
        assert_eq!(g.policies().draw, order);
        assert!(g.policies().discarded.is_empty());
        assert_eq!(g.shuffles(), [order]);
    }
}

#[test]
fn normal_legislation_does_not_shuffle_three_remaining_cards() {
    for n in 5..=10 {
        let mut cfg = setup(n);
        cfg.opening.as_mut().unwrap().deck =
            vec![F, F, L, F, F, L, F, F, L, F, F, L, F, F, L, F, L];
        let mut g = new_game(cfg).unwrap();
        for i in 0..6 {
            election(&mut g, (n - 1 + i) % n, i % n, No);
        }
        // Two red chaos policies, then four blue governments.
        for i in 5..9 {
            let p = i % n;
            let c = (i + 1) % n;
            election(&mut g, p, c, Yes);
            for seat in [p, c] {
                g.step(Seat(seat), Discard(F)).unwrap();
                assert_conserved(&g);
            }
        }
        assert_eq!(g.policies().draw, [L, F, L]);
        assert_eq!(g.policies().discarded, [F; 8]);
        assert!(g.shuffles().is_empty());
        election(&mut g, 9 % n, 10 % n, Yes);
        assert_eq!(g.observe(Seat(9 % n)).unwrap().hand, [L, F, L]);
    }
}
