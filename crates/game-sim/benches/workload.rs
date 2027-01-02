use game_core::{Config, Group, Protocol};
use game_sim::{DEFAULT_MAX_STEPS, DEFAULT_MAX_STEPS_GROUP_B, Task};

pub const BATCH_GAMES: usize = 64;
#[allow(dead_code)]
pub const BATCH_GAMES_GROUP_B: usize = 16;
#[allow(dead_code)]
pub const PARALLEL_WORKERS: usize = 4;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    A,
    BCompact,
    BStd,
}

#[allow(dead_code)]
impl Profile {
    pub const ALL: [Profile; 3] = [Profile::A, Profile::BCompact, Profile::BStd];

    pub fn name(self) -> &'static str {
        match self {
            Profile::A => "a",
            Profile::BCompact => "b-compact",
            Profile::BStd => "b-std",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "a" => Some(Profile::A),
            "b-compact" => Some(Profile::BCompact),
            "b-std" => Some(Profile::BStd),
            _ => None,
        }
    }

    pub fn batch_games(self) -> usize {
        match self {
            Profile::A => BATCH_GAMES,
            Profile::BCompact | Profile::BStd => BATCH_GAMES_GROUP_B,
        }
    }

    pub fn config(self, players: u8, seed: u64) -> Config {
        match self {
            Profile::A => Config {
                seed: Some(seed),
                ..Config::new(players)
            },
            Profile::BCompact => Config {
                group: Group::B,
                seed: Some(seed),
                protocol: Some(Protocol::compact()),
                ..Config::new(players)
            },
            Profile::BStd => Config {
                group: Group::B,
                seed: Some(seed),
                protocol: Some(Protocol::standard()),
                ..Config::new(players)
            },
        }
    }

    pub fn max_steps(self) -> usize {
        match self {
            Profile::A => DEFAULT_MAX_STEPS,
            Profile::BCompact | Profile::BStd => DEFAULT_MAX_STEPS_GROUP_B,
        }
    }
}

pub fn batch_tasks_for(profile: Profile, players: u8) -> Vec<Task> {
    (0..profile.batch_games() as u64)
        .map(|i| {
            Task::new(
                i.to_string(),
                profile.config(players, 31 + i),
                Some(117 + i),
                profile.max_steps(),
            )
        })
        .collect()
}

#[allow(dead_code)]
pub fn batch_tasks(players: u8) -> Vec<Task> {
    batch_tasks_for(Profile::A, players)
}
