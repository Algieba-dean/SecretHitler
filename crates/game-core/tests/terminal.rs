mod common;
use Ballot::Yes;
use common::*;
use game_core::*;

fn chaos(g: &mut Game, n: u8, rounds: u8) {
    for i in 0..3 * rounds {
        election(g, (n - 1 + i) % n, i % n, Ballot::No);
    }
}

#[test]
fn third_red_changes_only_subsequent_elections() {
    for n in 5..=10 {
        for hitler in [true, false] {
            let mut cfg = setup(n);
            let c = 9 % n;
            let opening = cfg.opening.as_mut().unwrap();
            opening.deck.reverse();
            opening.roles.swap(
                0,
                if hitler {
                    c as usize
                } else {
                    (10 % n) as usize
                },
            );
            let mut g = new_game(cfg).unwrap();
            chaos(&mut g, n, 3);
            election(&mut g, 8 % n, c, Yes);
            for i in 0..n {
                let view = g.observe(Seat(i)).unwrap();
                if hitler {
                    assert_eq!(
                        g.outcome(),
                        Some(Outcome {
                            winner: Party::Fascist,
                            reason: Reason::HitlerElected
                        })
                    );
                    assert!(view.hand.is_empty());
                    assert_eq!(g.policies().draw.len(), 14);
                } else {
                    assert_eq!(g.outcome(), None);
                    assert!(view.history.contains(&Event::NotHitler(Seat(c))));
                    assert_eq!(view.public.phase, Phase::PresidentDiscard);
                }
            }
        }
    }
}

#[test]
fn sixth_red_ends_immediately() {
    for n in 5..=10 {
        let mut cfg = setup(n);
        cfg.opening.as_mut().unwrap().deck.reverse();
        let mut g = new_game(cfg).unwrap();
        chaos(&mut g, n, 6);
        let outcome = Outcome {
            winner: Party::Fascist,
            reason: Reason::SixFascist,
        };
        assert_eq!(g.outcome(), Some(outcome));
        for i in 0..n {
            let before = g.observe(Seat(i)).unwrap();
            assert!(
                before
                    .history
                    .ends_with(&[Event::Enacted(Policy::Fascist), Event::Ended(outcome)])
            );
            assert_eq!(
                g.step(Seat(i), Action::Vote(Yes)),
                Err(Error::IllegalAction)
            );
            assert_eq!(g.observe(Seat(i)).unwrap(), before);
        }
    }
}
