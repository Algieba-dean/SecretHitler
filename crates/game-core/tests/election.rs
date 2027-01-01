use Action::{Nominate, Vote};
use Ballot::{No, Yes};
use game_core::*;

fn table(players: u8) -> Game {
    let mut deck = vec![Policy::Liberal; 6];
    deck.extend([Policy::Fascist; 11]);
    let mut roles = vec![Role::Liberal; players as usize];
    roles[0] = Role::Hitler;
    roles[1] = Role::Fascist;
    if players >= 7 {
        roles[2] = Role::Fascist;
    }
    if players >= 9 {
        roles[3] = Role::Fascist;
    }
    new_game(Config {
        opening: Some(Opening {
            president: Seat(players - 1),
            deck,
            roles,
        }),
        seed: Some(7),
        ..Config::new(players)
    })
    .unwrap()
}

#[test]
fn only_valid_nomination_opens_a_vote_for_everyone() {
    for n in 5..=10 {
        let mut game = table(n);
        let p = Seat(n - 1);
        let before = game.observe(p).unwrap();
        for (seat, action) in [
            (p, Nominate(p)),
            (p, Nominate(Seat(n))),
            (Seat(0), Nominate(Seat(1))),
            (p, Vote(No)),
        ] {
            assert_eq!(game.step(seat, action), Err(Error::IllegalAction));
            assert_eq!(game.observe(p).unwrap(), before);
        }
        let view = game.step(p, Nominate(Seat(1))).unwrap();
        assert_eq!(view.public.phase, Phase::Voting(Seat(1)));
        for seat in (0..n).map(Seat) {
            assert_eq!(
                game.observe(seat).unwrap().history,
                [Event::Nominated(Government {
                    president: p,
                    chancellor: Seat(1)
                })]
            );
            assert_eq!(game.legal_actions(seat).unwrap(), [Vote(Yes), Vote(No)]);
        }
    }
}

#[test]
fn pending_ballots_do_not_leak_through_observations_choices_or_rejections() {
    let mut a = table(7);
    let mut b = table(7);
    let observer = Seat(4);
    for game in [&mut a, &mut b] {
        game.step(Seat(6), Nominate(Seat(1))).unwrap();
    }
    a.step(Seat(0), Vote(No)).unwrap();
    a.step(Seat(2), Vote(Yes)).unwrap();
    b.step(Seat(2), Vote(No)).unwrap();
    b.step(Seat(3), Vote(Yes)).unwrap();
    b.step(Seat(0), Vote(Yes)).unwrap();
    assert_ne!(a.observe(Seat(2)), b.observe(Seat(2)));
    assert_eq!(a.observe(observer), b.observe(observer));
    assert_eq!(a.legal_actions(observer), b.legal_actions(observer));
    assert_eq!(
        a.step(observer, Nominate(Seat(3))),
        b.step(observer, Nominate(Seat(3)))
    );
    let own = a.step(observer, Vote(Yes)).unwrap();
    assert_eq!(own.history.last(), Some(&Event::Voted(Yes)));
    assert_eq!(Ok(own), b.step(observer, Vote(Yes)));
    for game in [&mut a, &mut b] {
        assert!(game.legal_actions(observer).unwrap().is_empty());
        assert_eq!(game.step(observer, Vote(No)), Err(Error::IllegalAction));
    }
    assert_eq!(a.observe(observer), b.observe(observer));
}

#[test]
fn tie_reveals_in_seat_order_rotates_and_leaves_no_trace_of_rejected_inputs() {
    let mut game = table(6);
    let mut clean = table(6);
    for p in [Seat(5), Seat(0)] {
        assert_eq!(game.step(p, Nominate(p)), Err(Error::IllegalAction));
        assert_eq!(
            game.step(Seat(2), Nominate(Seat(1))),
            Err(Error::IllegalAction)
        );
        for g in [&mut game, &mut clean] {
            g.step(p, Nominate(Seat(1))).unwrap();
        }
        for (seat, vote) in [(5, Yes), (0, No), (1, Yes), (4, No), (2, No)] {
            game.step(Seat(seat), Vote(vote)).unwrap();
            clean.step(Seat(seat), Vote(vote)).unwrap();
            assert_eq!(game.step(Seat(seat), Vote(No)), Err(Error::IllegalAction));
            assert_eq!(
                game.observe(Seat(3)).unwrap().public.phase,
                Phase::Voting(Seat(1))
            );
        }
        let view = game.step(Seat(3), Vote(Yes)).unwrap();
        assert_eq!(Ok(view.clone()), clean.step(Seat(3), Vote(Yes)));
        assert_eq!(view.public.phase, Phase::Nomination);
        assert_eq!(
            view.public.president,
            if p == Seat(5) { Seat(0) } else { Seat(1) }
        );
        assert_eq!(view.public.tracker, if p == Seat(5) { 1 } else { 2 });
        assert_eq!(view.public.last_government, None);
        for seat in (0..6).map(Seat) {
            assert_eq!(game.observe(seat), clean.observe(seat));
            assert_eq!(game.legal_actions(seat), clean.legal_actions(seat));
            assert_eq!(
                game.observe(seat).unwrap().history.last(),
                Some(&Event::Revealed {
                    votes: vec![
                        (Seat(0), No),
                        (Seat(1), Yes),
                        (Seat(2), No),
                        (Seat(3), Yes),
                        (Seat(4), No),
                        (Seat(5), Yes)
                    ],
                    elected: false
                })
            );
        }
    }
}

#[test]
fn narrow_majority_installs_government_without_resetting_tracker() {
    for (n, needed) in [(5, 3), (6, 4), (7, 4), (8, 5), (9, 5), (10, 6)] {
        let mut game = table(n);
        game.step(Seat(n - 1), Nominate(Seat(2))).unwrap();
        for i in 0..n {
            game.step(Seat(i), Vote(if i < needed - 1 { Yes } else { No }))
                .unwrap();
        }
        let proposed = game.step(Seat(0), Nominate(Seat(1))).unwrap();
        assert_eq!(proposed.public.last_government, None);
        for i in 0..n {
            game.step(Seat(i), Vote(if i < needed { Yes } else { No }))
                .unwrap();
        }
        let view = game.observe(Seat(1)).unwrap();
        assert!(
            view.history
                .iter()
                .any(|e| matches!(e, Event::Revealed { elected: true, .. }))
        );
        assert_eq!(view.public.tracker, 1);
        assert_eq!(
            view.public.last_government,
            Some(Government {
                president: Seat(0),
                chancellor: Seat(1)
            })
        );
        assert_eq!(view.public.phase, Phase::PresidentDiscard);
        assert!(view.public.term_limited(Seat(1)));
        assert_eq!(view.public.term_limited(Seat(0)), n > 5);
        assert!(!view.public.term_limited(Seat(2)));
        assert_eq!(
            game.step(Seat(0), Nominate(Seat(3))),
            Err(Error::IllegalAction)
        );
    }
}
