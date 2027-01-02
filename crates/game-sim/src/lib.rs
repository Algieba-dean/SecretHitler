mod batch;
pub use batch::*;
use game_core::{Action, Config, Error, Game, Seat, new_game};
use rand::{
    SeedableRng, TryRngCore,
    rngs::{OsRng, StdRng},
    seq::IndexedRandom,
};

pub const DEFAULT_MAX_STEPS: usize = 512;

/// Resolve an explicit seed or obtain a fresh starting seed from the OS.
pub fn resolve_seed(seed: Option<u64>) -> Result<u64, Error> {
    match seed {
        Some(seed) => Ok(seed),
        None => OsRng.try_next_u64().map_err(|_| Error::Entropy),
    }
}

#[derive(Debug)]
pub struct Run {
    pub game: Game,
    pub anomaly: Option<Anomaly>,
    pub policy_seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum AnomalyCause {
    StepLimit,
    NoLegalAction,
}

// Uniform play needs only the legal subset of the player's inputs.
struct RandomPlayer(StdRng);

impl RandomPlayer {
    fn choose(&mut self, legal: &[Action]) -> Option<Action> {
        legal.choose(&mut self.0).copied()
    }
}

/// Run one game, automatically obtaining missing seeds independently.
/// An exhausted budget yields a replayable anomaly unless the last action won.
pub fn run_random(
    mut config: Config,
    policy_seed: Option<u64>,
    max_steps: usize,
) -> Result<Run, Error> {
    let count = config.players;
    let rules = config.rules;
    let group = config.group;
    config.seed = Some(resolve_seed(config.seed)?);
    let mut game = new_game(config)?;
    let policy_seed = resolve_seed(policy_seed)?;
    let mut root = StdRng::seed_from_u64(policy_seed);
    let mut players: Vec<_> = (0..count)
        .map(|_| RandomPlayer(StdRng::from_rng(&mut root)))
        .collect();
    'play: while !game.is_terminal() && game.position() < max_steps {
        for (seat, player) in (0..count).map(Seat).zip(&mut players) {
            let legal = game.legal_actions(seat)?;
            if !legal.is_empty() {
                let action = player.choose(&legal).ok_or(Error::IllegalAction)?;
                game.step(seat, action)?;
                continue 'play;
            }
        }
        break;
    }
    let anomaly = if game.is_terminal() {
        None
    } else {
        let cause = if game.position() == max_steps {
            AnomalyCause::StepLimit
        } else {
            AnomalyCause::NoLegalAction
        };
        Some(Anomaly {
            rules,
            group,
            players: count,
            policy_seed,
            seed: game.seed(),
            position: game.position(),
            cause,
            expected: "Terminal".into(),
            actual: format!("{cause:?} ({:?})", game.public().phase),
            record: game.record().map_err(|_| Error::Record)?,
        })
    };
    Ok(Run {
        game,
        policy_seed,
        anomaly,
    })
}

/// Trusted diagnostic. Includes all private information through position.
#[derive(Debug, serde::Serialize)]
pub struct Anomaly {
    pub rules: u32,
    pub group: game_core::Group,
    pub players: u8,
    pub seed: u64,
    pub policy_seed: u64,
    pub position: usize,
    pub cause: AnomalyCause,
    pub expected: String,
    pub actual: String,
    pub record: String,
}
