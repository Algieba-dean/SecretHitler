use game_core::Config;
use game_sim::{DEFAULT_MAX_STEPS, Task};

pub const BATCH_GAMES: usize = 64;
#[allow(dead_code)]
pub const PARALLEL_WORKERS: usize = 4;

pub fn batch_tasks(players: u8) -> Vec<Task> {
    (0..BATCH_GAMES as u64)
        .map(|i| {
            Task::new(
                i.to_string(),
                Config {
                    seed: Some(31 + i),
                    ..Config::new(players)
                },
                Some(117 + i),
                DEFAULT_MAX_STEPS,
            )
        })
        .collect()
}
