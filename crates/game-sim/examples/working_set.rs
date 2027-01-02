#[path = "../benches/workload.rs"]
mod workload;

use game_sim::{RecordMode, run_batch};
use std::io::{self, Write};
use workload::Profile;

fn main() {
    let mut args = std::env::args().skip(1);
    let first = args.next().unwrap();
    let (profile, n_str, mode_str) = if let Some(p) = Profile::parse(&first) {
        (p, args.next().unwrap(), args.next().unwrap())
    } else {
        (Profile::A, first, args.next().unwrap())
    };
    let n = n_str.parse().unwrap();
    let mode = match mode_str.as_str() {
        "summary" => RecordMode::Summary,
        "full" => RecordMode::Full,
        _ => panic!("expected summary or full"),
    };
    let tasks = workload::batch_tasks_for(profile, n);
    let batch_games = profile.batch_games();
    let result = run_batch(tasks, 1, mode).unwrap();
    assert!(
        result.anomalies.is_empty(),
        "unexpected anomalies for {}-{n}: {:?}",
        profile.name(),
        result.anomalies.keys().collect::<Vec<_>>()
    );
    assert_eq!(result.results.len(), batch_games);
    let total_steps: usize = result.results.values().map(|r| r.summary.length).sum();
    println!("{batch_games} {total_steps}");
    io::stdout().flush().unwrap();
    // Keep this batch alive until the parent reads the Windows working set.
    io::stdin().read_line(&mut String::new()).unwrap();
    std::hint::black_box(result);
}
