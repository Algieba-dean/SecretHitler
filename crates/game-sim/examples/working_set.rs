use game_core::Config;
use game_sim::{DEFAULT_MAX_STEPS, RecordMode, Task, run_batch};
use std::io::{self, Write};

fn main() {
    let mut args = std::env::args().skip(1);
    let n = args.next().unwrap().parse().unwrap();
    let mode = match args.next().as_deref() {
        Some("summary") => RecordMode::Summary,
        Some("full") => RecordMode::Full,
        _ => panic!("expected summary or full"),
    };
    let tasks = (0..64)
        .map(|i| Task {
            id: i.to_string(),
            config: Config {
                seed: Some(31 + i),
                ..Config::new(n)
            },
            policy_seed: Some(117 + i),
            max_steps: DEFAULT_MAX_STEPS,
        })
        .collect();
    let result = run_batch(tasks, 1, mode).unwrap();
    assert_eq!(result.results.len(), 64);
    println!(
        "{}",
        result
            .results
            .values()
            .map(|r| r.summary.length)
            .sum::<usize>()
    );
    io::stdout().flush().unwrap();
    // Keep this batch alive until the parent reads the Windows working set.
    io::stdin().read_line(&mut String::new()).unwrap();
    std::hint::black_box(result);
}
