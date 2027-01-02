mod common;
use common::*;
use game_core::*;

fn special_election(n: u8) -> Game {
    let mut cfg = setup(n);
    cfg.opening.as_mut().unwrap().deck.reverse();
    let mut g = new_game(cfg).unwrap();
    for (p, c) in [(n - 1, 1), (0, 2), (1, 3)] {
        election(&mut g, p, c, Ballot::Yes);
        for seat in [p, c] {
            g.step(Seat(seat), Action::Discard(Policy::Fascist))
                .unwrap();
            assert_conserved(&g);
        }
        if p == 0 || (p == n - 1 && n >= 9) {
            g.step(
                Seat(p),
                Action::Investigate(Seat(if p == 0 { 4 } else { 2 })),
            )
            .unwrap();
        }
    }
    g
}

#[test]
fn special_election_resumes_original_rotation_once_after_either_result() {
    for n in 7..=10 {
        for target in [2, 3] {
            for vote in [Ballot::No, Ballot::Yes] {
                let mut g = special_election(n);
                let before = g.observe(Seat(1)).unwrap();
                assert_eq!(
                    before.public.phase,
                    Phase::Executive(Power::SpecialElection)
                );
                let call = Action::SpecialElection(Seat(target));
                assert_eq!(
                    g.step(Seat(1), Action::SpecialElection(Seat(1))),
                    Err(Error::IllegalAction)
                );
                assert_eq!(g.step(Seat(0), call), Err(Error::IllegalAction));
                assert_eq!(g.observe(Seat(1)).unwrap(), before);
                g.step(Seat(1), call).unwrap();
                for limited in [1, 3] {
                    assert_eq!(
                        g.step(Seat(target), Action::Nominate(Seat(limited))),
                        Err(Error::IllegalAction)
                    );
                }
                election(&mut g, target, 4, vote);
                if vote == Ballot::Yes {
                    for seat in [target, 4] {
                        g.step(Seat(seat), Action::Discard(Policy::Fascist))
                            .unwrap();
                        assert_conserved(&g);
                    }
                }
                let public = g.observe(Seat(2)).unwrap().public;
                assert_eq!(public.president, Seat(2));
                assert_eq!(public.phase, Phase::Nomination);
                assert_eq!(public.tracker, u8::from(vote == Ballot::No));
                election(&mut g, 2, 5, Ballot::No);
                for seat in 0..n {
                    let view = g.observe(Seat(seat)).unwrap();
                    assert_eq!(view.public.president, Seat(3));
                    assert!(view.history.contains(&Event::SpecialElectionCalled {
                        president: Seat(1),
                        target: Seat(target)
                    }));
                }
            }
        }
    }
}
