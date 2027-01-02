mod common;
use Policy::{Fascist as F, Liberal as L};
use common::*;
use game_core::*;

fn fourth_red(n: u8, swap: bool, special: u8) -> Game {
    let mut cfg = setup(n);
    let opening = cfg.opening.as_mut().unwrap();
    opening.deck = [L, F, F].repeat(5);
    opening.deck.extend([L, F]);
    if swap {
        opening.roles.swap(1, 3);
    }
    let mut g = new_game(cfg).unwrap();
    for (p, c) in [
        (n - 1, 1),
        (0, 2),
        (1, 3),
        (special, if special == 2 { 4 } else { 2 }),
    ] {
        election(&mut g, p, c, Ballot::Yes);
        for (seat, card) in [(p, L), (c, F)] {
            g.step(Seat(seat), Action::Discard(card)).unwrap();
            assert_conserved(&g);
        }
        if p == n - 1 && n >= 9 {
            g.step(Seat(p), Action::Investigate(Seat(2))).unwrap();
        }
        if p == 0 && n >= 7 {
            g.step(Seat(p), Action::Investigate(Seat(4))).unwrap();
        }
        if p == 1 {
            let action = if n >= 7 {
                Action::SpecialElection(Seat(special))
            } else {
                Action::Peek
            };
            g.step(Seat(p), action).unwrap();
        }
    }
    g
}

#[test]
fn executing_hitler_ends_game_once() {
    for n in 5..=10 {
        let mut g = fourth_red(n, false, 2);
        assert_eq!(g.opening().roles[0], Role::Hitler);
        let kill = Action::Execute(Seat(0));
        for (actor, action) in [
            (1, kill),
            (2, Action::Execute(Seat(2))),
            (2, Action::Execute(Seat(n))),
        ] {
            assert_eq!(g.step(Seat(actor), action), Err(Error::IllegalAction));
        }
        let view = g.step(Seat(2), kill).unwrap();
        let outcome = Outcome {
            winner: Party::Liberal,
            reason: Reason::HitlerExecuted,
        };
        assert_eq!(g.outcome(), Some(outcome));
        assert_eq!(view.public.phase, Phase::Terminal);
        assert!(
            view.history
                .ends_with(&[Event::Executed(Seat(0)), Event::Ended(outcome)])
        );
        let done = g.snapshot();
        assert_eq!(g.step(Seat(2), kill), Err(Error::IllegalAction));
        assert_eq!(g.snapshot(), done);
    }
}

#[test]
fn execution_keeps_party_secret_and_only_survivors_vote() {
    let mut views = vec![];
    for (swap, role) in [(false, Role::Liberal), (true, Role::Fascist)] {
        let mut g = fourth_red(6, swap, 2);
        assert_eq!(g.opening().roles[3], role);
        let view = g.step(Seat(2), Action::Execute(Seat(3))).unwrap();
        assert_eq!(view.public.phase, Phase::Nomination);
        assert_eq!(view.public.president, Seat(4));
        assert_eq!(view.public.players, 6);
        assert_eq!(view.history.last(), Some(&Event::Executed(Seat(3))));
        views.push(view);
        assert_eq!(
            g.legal_actions(Seat(4)).unwrap(),
            [0, 1, 2, 5].map(|s| Action::Nominate(Seat(s)))
        );
        assert_eq!(
            g.step(Seat(4), Action::Nominate(Seat(3))),
            Err(Error::IllegalAction)
        );
        g.step(Seat(4), Action::Nominate(Seat(2))).unwrap();
        assert!(g.legal_actions(Seat(3)).unwrap().is_empty());
        assert_eq!(
            g.step(Seat(3), Action::Vote(Ballot::Yes)),
            Err(Error::IllegalAction)
        );
        for i in [0, 1, 2, 4, 5] {
            g.step(
                Seat(i),
                Action::Vote(if i < 3 { Ballot::Yes } else { Ballot::No }),
            )
            .unwrap();
        }
        let elected = g.observe(Seat(5)).unwrap();
        assert_eq!(elected.public.phase, Phase::PresidentDiscard);
        assert!(elected.history.contains(&Event::Revealed {
            votes: vec![
                (Seat(0), Ballot::Yes),
                (Seat(1), Ballot::Yes),
                (Seat(2), Ballot::Yes),
                (Seat(4), Ballot::No),
                (Seat(5), Ballot::No)
            ],
            elected: true
        }));
    }
    assert_eq!(views[0], views[1]);
}

#[test]
fn fifth_red_requires_a_different_target_then_unlocks_veto() {
    for n in 5..=10 {
        let mut g = fourth_red(n, false, 2);
        g.step(Seat(2), Action::Execute(Seat(3))).unwrap();
        let fifth = if n >= 7 { 2 } else { 4 };
        g.step(Seat(fifth), Action::Nominate(Seat(1))).unwrap();
        for i in (0..n).filter(|&i| i != 3) {
            g.step(Seat(i), Action::Vote(Ballot::Yes)).unwrap();
        }
        g.step(Seat(fifth), Action::Discard(L)).unwrap();
        assert_eq!(
            g.step(Seat(1), Action::RequestVeto),
            Err(Error::IllegalAction)
        );
        g.step(Seat(1), Action::Discard(F)).unwrap();
        assert_conserved(&g);
        assert_eq!(
            g.step(Seat(fifth), Action::Execute(Seat(3))),
            Err(Error::IllegalAction)
        );
        let mut branch = g.fork();
        let p = match n {
            5 => 0,
            6 => 5,
            _ => 4,
        };
        let alternate = if n >= 7 { 4 } else { 2 };
        let next = if n >= 7 { 5 } else { p };
        let public = branch
            .step(Seat(fifth), Action::Execute(Seat(alternate)))
            .unwrap()
            .public;
        assert!(public.term_limited(Seat(1)));
        assert_eq!(public.term_limited(Seat(fifth)), n >= 8);
        if n <= 7 {
            assert_eq!(
                branch.step(Seat(next), Action::Nominate(Seat(1))),
                Err(Error::IllegalAction)
            );
            branch
                .step(Seat(next), Action::Nominate(Seat(fifth)))
                .unwrap();
        }
        let view = g.step(Seat(fifth), Action::Execute(Seat(1))).unwrap();
        assert_eq!(view.public.executed, [Seat(3), Seat(1)]);
        assert_eq!(view.public.president, Seat(p));
        g.step(Seat(p), Action::Nominate(Seat(if n >= 7 { 5 } else { 2 })))
            .unwrap();
        for i in (0..n).filter(|&i| i != 3 && i != 1) {
            g.step(Seat(i), Action::Vote(Ballot::Yes)).unwrap();
        }
        let card = g.observe(Seat(p)).unwrap().hand[0];
        g.step(Seat(p), Action::Discard(card)).unwrap();
        g.step(Seat(if n >= 7 { 5 } else { 2 }), Action::RequestVeto)
            .unwrap();
        let after = g.step(Seat(p), Action::AcceptVeto).unwrap();
        assert_eq!(after.public.tracker, 1);
        assert_conserved(&g);
    }
}

#[test]
fn restored_special_election_resumes_after_the_caller_even_when_executed() {
    for n in 7..=10 {
        let g = fourth_red(n, false, 4);
        for (target, next) in [(1, 2), (2, 3)] {
            let mut branch = Game::restore(&g.snapshot());
            let state = branch
                .step(Seat(4), Action::Execute(Seat(target)))
                .unwrap()
                .public;
            assert_eq!(state.president, Seat(next));
            assert_eq!(state.phase, Phase::Nomination);
            let replay = Replay::load(&branch.record().unwrap()).unwrap();
            assert_eq!(replay.at(g.position()).unwrap(), g);
            assert_eq!(replay.from_start(branch.position()).unwrap(), branch);
        }
    }
}
