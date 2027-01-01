use game_core::*;
pub fn setup(players: u8) -> Config {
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
    Config {
        opening: Some(Opening {
            president: Seat(players - 1),
            deck,
            roles,
        }),
        seed: Some(7),
        ..Config::new(players)
    }
}

pub fn election(g: &mut Game, p: u8, c: u8, b: Ballot) {
    let n = g
        .step(Seat(p), Action::Nominate(Seat(c)))
        .unwrap()
        .public
        .players;
    assert_conserved(g);
    for i in 0..n {
        g.step(Seat(i), Action::Vote(b)).unwrap();
        assert_conserved(g);
    }
}

pub fn assert_conserved(g: &Game) {
    let state = g.observe(Seat(0)).unwrap().public;
    let cards = g.policies();
    for (policy, enacted, total) in [
        (Policy::Liberal, state.liberal, 6),
        (Policy::Fascist, state.fascist, 11),
    ] {
        let remaining = cards
            .draw
            .iter()
            .chain(&cards.hand)
            .chain(&cards.discarded)
            .filter(|&&p| p == policy)
            .count();
        assert_eq!(
            remaining + enacted as usize,
            total,
            "{policy:?} at {:?}",
            state.phase
        );
    }
}
