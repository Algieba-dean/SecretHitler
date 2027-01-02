//! Test bridge for tests/python/test_parity.py. Input and output are omniscient.
use game_core::{Action, Config, Game, Policy, Seat, new_game};
use serde_json::{Value, json};

type Move = (Seat, Action, Option<Vec<Policy>>);

fn views(game: &Game, players: u8) -> Vec<Value> {
    (0..players)
        .map(|index| {
            let seat = Seat(index);
            json!([
                game.observe(seat).unwrap(),
                game.legal_actions(seat).unwrap()
            ])
        })
        .collect()
}

fn main() {
    let (config, moves): (Config, Vec<Move>) =
        serde_json::from_reader(std::io::stdin().lock()).unwrap();
    let players = config.players;
    let mut game = new_game(config).unwrap();
    let mut trace = vec![views(&game, players)];
    for (seat, action, order) in moves {
        match order {
            Some(deck) => game.step_with_shuffle(seat, action, deck),
            None => game.step(seat, action),
        }
        .unwrap_or_else(|error| {
            panic!(
                "at position {}: {seat:?} {action:?} {error:?}, {:?}",
                game.position(),
                game.observe(seat).unwrap().public
            )
        });
        trace.push(views(&game, players));
    }
    println!(
        "{}",
        json!({"views": trace, "record": game.record().unwrap()})
    );
}
