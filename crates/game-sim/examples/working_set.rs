#[path = "../benches/workload.rs"]
mod workload;

use game_sim::{RecordMode, run_batch};
use std::io::{self, Write};

fn main() {
    let mut args = std::env::args().skip(1);
    let n = args.next().unwrap().parse().unwrap();
    let mode = match args.next().as_deref() {
        Some("summary") => RecordMode::Summary,
        Some("full") => RecordMode::Full,
        _ => panic!("expected summary or full"),
    };
    let tasks = workload::batch_tasks(n);
    let result = run_batch(tasks, 1, mode).unwrap();
    assert_eq!(result.results.len(), workload::BATCH_GAMES);
    let total_steps: usize = result.results.values().map(|r| r.summary.length).sum();
    println!("{} {}", workload::BATCH_GAMES, total_steps);
    io::stdout().flush().unwrap();
    // Keep this batch alive until the parent reads the Windows working set.
    io::stdin().read_line(&mut String::new()).unwrap();
    std::hint::black_box(result);
}
