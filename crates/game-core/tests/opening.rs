use game_core::*;

#[test]
fn rejects_unsupported_configurations() {
    for players in [0, 4, 11, 255] {
        assert!(matches!(
            new_game(Config::new(players)),
            Err(Error::Players)
        ));
    }
    let mut config = Config::new(5);
    assert_eq!(config.group, Group::A);
    assert_eq!(config.rules, 1);
    config.protocol = Some(Protocol::standard());
    assert!(matches!(new_game(config), Err(Error::Protocol)));
    let mut config = Config::new(5);
    config.rules = 2;
    assert!(matches!(new_game(config), Err(Error::Rules)));
    assert_eq!(new_game(Config::new(5)), Err(Error::Seed));
}

#[test]
fn recorded_seed_reproduces_the_deal_for_each_board() {
    for (players, liberal, fascist) in [
        (5, 3, 1),
        (6, 4, 1),
        (7, 4, 2),
        (8, 5, 2),
        (9, 5, 3),
        (10, 6, 3),
    ] {
        let mut cfg = Config::new(players);
        cfg.seed = Some(7 + u64::from(players));
        let game = new_game(cfg).unwrap();
        let deal = game.opening();
        assert_eq!(deal.roles.len(), players as usize);
        for (role, expected) in [
            (Role::Liberal, liberal),
            (Role::Fascist, fascist),
            (Role::Hitler, 1),
        ] {
            assert_eq!(deal.roles.iter().filter(|&&r| r == role).count(), expected);
        }
        assert_eq!(deal.deck.len(), 17);
        assert_eq!(
            deal.deck.iter().filter(|&&p| p == Policy::Liberal).count(),
            6
        );
        assert_eq!(
            deal.deck.iter().filter(|&&p| p == Policy::Fascist).count(),
            11
        );
        assert!(deal.president.0 < players);
        let mut replay = Config::new(players);
        replay.seed = Some(game.seed());
        assert_eq!(new_game(replay).unwrap().opening(), deal);
    }
}

fn fixture() -> Opening {
    use Role::*;
    let mut deck = vec![Policy::Fascist; 11];
    deck.extend([Policy::Liberal; 6]);
    Opening {
        roles: vec![Hitler, Fascist, Fascist, Liberal, Liberal, Liberal, Liberal],
        deck,
        president: Seat(6),
    }
}

#[test]
fn accepts_only_legal_injected_deals() {
    let start = |opening| {
        new_game(Config {
            opening: Some(opening),
            seed: Some(7),
            ..Config::new(7)
        })
    };
    assert_eq!(start(fixture()).unwrap().opening(), &fixture());
    for corrupt in [
        |o: &mut Opening| o.roles[1] = Role::Hitler,
        |o: &mut Opening| o.roles[1] = Role::Liberal,
        |o: &mut Opening| o.roles.clear(),
        |o: &mut Opening| o.deck[0] = Policy::Liberal,
        |o: &mut Opening| o.deck.clear(),
        |o: &mut Opening| o.president = Seat(7),
    ] {
        let mut deal = fixture();
        corrupt(&mut deal);
        assert!(matches!(start(deal), Err(Error::Opening)));
    }
}

#[test]
fn starting_knowledge_depends_on_role_and_table_size() {
    for players in 5..=10 {
        let mut cfg = Config::new(players);
        cfg.seed = Some(100 + u64::from(players));
        let game = new_game(cfg).unwrap();
        let deal = game.opening();
        for (i, &role) in deal.roles.iter().enumerate() {
            let seat = Seat(i as u8);
            let view = game.observe(seat).unwrap();
            assert_eq!(view.seat, seat);
            assert_eq!(view.public.players, players);
            assert_eq!(view.public.president, deal.president);
            let mut known = vec![None; players as usize];
            known[i] = Some(role);
            match (role, players) {
                (Role::Fascist, _) | (Role::Hitler, 5 | 6) => {
                    for (j, &other) in deal.roles.iter().enumerate() {
                        if other != Role::Liberal {
                            known[j] = Some(other);
                        }
                    }
                }
                _ => {}
            }
            assert_eq!(view.known_roles, known);
        }
        assert_eq!(game.observe(Seat(players)), Err(Error::Seat));
    }
}

#[test]
fn only_the_first_president_may_nominate_any_other_seat() {
    for players in 5..=10 {
        let mut cfg = Config::new(players);
        cfg.seed = Some(200 + u64::from(players));
        let game = new_game(cfg).unwrap();
        let president = game.opening().president;
        for seat in (0..players).map(Seat) {
            let actions = game.legal_actions(seat).unwrap();
            let view = game.observe(seat).unwrap();
            assert_eq!(view.legal_actions, actions);
            if seat == president {
                assert_eq!(actions.len(), players as usize - 1);
                for target in (0..players).map(Seat) {
                    assert_eq!(actions.contains(&Action::Nominate(target)), target != seat);
                }
            } else {
                assert!(actions.is_empty());
            }
        }
        assert_eq!(game.legal_actions(Seat(players)), Err(Error::Seat));
    }
}

#[test]
fn hidden_swap_is_invisible_to_liberal_president_but_visible_to_fascist() {
    let start = |opening| {
        new_game(Config {
            opening: Some(opening),
            seed: Some(7),
            ..Config::new(7)
        })
        .unwrap()
    };
    let a = start(fixture());
    let mut other = fixture();
    other.roles.swap(0, 1);
    other.deck.reverse();
    let b = start(other);
    assert_eq!(a.observe(Seat(6)), b.observe(Seat(6)));
    assert_eq!(a.legal_actions(Seat(6)), b.legal_actions(Seat(6)));
    assert_ne!(a.observe(Seat(2)), b.observe(Seat(2)));
}
