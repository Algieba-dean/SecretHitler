mod common;
use Policy::{Fascist as F, Liberal as L};
use common::*;
use game_core::*;

fn red(g: &mut Game, p: u8, c: u8) {
    election(g, p, c, Ballot::Yes);
    for seat in [p, c] {
        g.step(Seat(seat), Action::Discard(F)).unwrap();
        assert_conserved(g);
    }
}

#[test]
fn investigation_is_mandatory_publicly_targeted_and_privately_party_only() {
    for n in 7..=10 {
        let mut views = vec![];
        for (swap, party) in [
            (1, Party::Fascist),
            (0, Party::Fascist),
            (4, Party::Liberal),
        ] {
            let mut cfg = setup(n);
            let opening = cfg.opening.as_mut().unwrap();
            opening.deck.reverse();
            opening.roles.swap(1, swap);
            opening.president = Seat(n - 2);
            let mut g = new_game(cfg).unwrap();
            red(&mut g, n - 2, 1);
            let p = if n <= 8 {
                red(&mut g, n - 1, 2);
                Seat(n - 1)
            } else {
                Seat(n - 2)
            };
            let action = Action::Investigate(Seat(1));
            assert_eq!(
                g.legal_actions(p).unwrap(),
                (0..n)
                    .map(Seat)
                    .filter(|&s| s != p)
                    .map(Action::Investigate)
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                g.step(p, Action::Nominate(Seat(3))),
                Err(Error::IllegalAction)
            );
            assert_eq!(g.step(Seat(3), action), Err(Error::IllegalAction));
            let before = g.observe(p).unwrap();
            let view = g.step(p, action).unwrap();
            assert_eq!(view.public.phase, Phase::Nomination);
            assert_eq!(view.public.president, Seat((p.0 + 1) % n));
            assert_eq!(view.known_roles, before.known_roles);
            assert!(
                view.history
                    .ends_with(&[Event::Investigated(Seat(1)), Event::PartyRevealed(party)])
            );
            for seat in (0..n).map(Seat).filter(|&s| s != p) {
                assert_eq!(
                    g.observe(seat).unwrap().history.last(),
                    Some(&Event::Investigated(Seat(1)))
                );
            }
            let witness = Seat(5);
            views.push((
                view,
                g.observe(witness).unwrap(),
                g.legal_actions(witness).unwrap(),
                g.step(witness, action).unwrap_err(),
            ));
        }
        assert_eq!(views[0], views[1]);
        assert_ne!(views[0].0, views[2].0);
        assert_eq!(views[0].1, views[2].1);
        assert_eq!(views[0].2, views[2].2);
        assert_eq!(views[0].3, views[2].3);
    }
}

#[test]
fn second_president_cannot_reinvestigate_the_same_target() {
    for n in 9..=10 {
        let mut cfg = setup(n);
        cfg.opening.as_mut().unwrap().deck.reverse();
        let mut g = new_game(cfg).unwrap();
        red(&mut g, n - 1, 1);
        let repeated = Action::Investigate(Seat(2));
        g.step(Seat(n - 1), repeated).unwrap();
        red(&mut g, 0, 2);
        let before = g.observe(Seat(0)).unwrap();
        assert!(!g.legal_actions(Seat(0)).unwrap().contains(&repeated));
        assert_eq!(g.step(Seat(0), repeated), Err(Error::IllegalAction));
        assert_eq!(g.observe(Seat(0)).unwrap(), before);
        let after = g.step(Seat(0), Action::Investigate(Seat(4))).unwrap();
        assert_eq!(after.public.president, Seat(1));
        assert_eq!(
            after.history.last(),
            Some(&Event::PartyRevealed(Party::Liberal))
        );
    }
}

#[test]
fn mandatory_private_peek_preserves_the_next_draw() {
    for n in 5..=6 {
        let mut witnesses = vec![];
        for top in [[F, F, L], [L, F, F]] {
            let mut cfg = setup(n);
            let opening = cfg.opening.as_mut().unwrap();
            opening.deck.reverse();
            opening.deck[9..12].copy_from_slice(&top);
            let mut g = new_game(cfg).unwrap();
            for (p, c) in [(n - 1, 1), (0, 2), (1, 3)] {
                red(&mut g, p, c);
            }
            assert_eq!(g.legal_actions(Seat(1)).unwrap(), [Action::Peek]);
            assert_eq!(
                g.step(Seat(1), Action::Nominate(Seat(4))),
                Err(Error::IllegalAction)
            );
            let cards = g.policies().clone();
            let mut others = vec![];
            for seat in (0..n).map(Seat).filter(|&s| s != Seat(1)) {
                assert!(g.legal_actions(seat).unwrap().is_empty());
                assert_eq!(g.step(seat, Action::Peek), Err(Error::IllegalAction));
            }
            let view = g.step(Seat(1), Action::Peek).unwrap();
            assert_eq!(view.public.president, Seat(2));
            assert_eq!(view.public.phase, Phase::Nomination);
            assert_eq!(view.history.last(), Some(&Event::Peeked(top)));
            assert_eq!(g.policies(), &cards);
            assert_conserved(&g);
            for seat in (0..n).map(Seat).filter(|&s| s != Seat(1)) {
                let view = g.observe(seat).unwrap();
                assert!(!view.history.iter().any(|e| matches!(e, Event::Peeked(_))));
                others.push((
                    view,
                    g.legal_actions(seat).unwrap(),
                    g.step(seat, Action::Peek).unwrap_err(),
                ));
            }
            witnesses.push(others);
            election(&mut g, 2, 4, Ballot::Yes);
            assert_eq!(g.observe(Seat(2)).unwrap().hand, top);
            assert!(
                g.observe(Seat(1))
                    .unwrap()
                    .history
                    .contains(&Event::Peeked(top))
            );
        }
        assert_eq!(witnesses[0], witnesses[1]);
    }
}
