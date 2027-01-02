mod workload;

use criterion::{Criterion, criterion_group, criterion_main};
use game_core::{Replay, Seat};
use game_sim::{RecordMode, run_batch, run_random};
use std::time::Duration;
use workload::Profile;

fn benchmarks(c: &mut Criterion) {
    for profile in Profile::ALL {
        let batch_games = profile.batch_games();
        for n in 5..=10 {
            let tasks = workload::batch_tasks_for(profile, n);

            for (name, mode) in [("summary", RecordMode::Summary), ("full", RecordMode::Full)] {
                let mut group = c.benchmark_group(format!("{}-{n}-{name}", profile.name()));
                let run = || {
                    let t = &tasks[0];
                    let r = run_random(t.spec.config.clone(), t.spec.policy_seed, t.spec.max_steps)
                        .unwrap();
                    assert!(r.anomaly.is_none());
                    let text = (mode == RecordMode::Full).then(|| r.game.record().unwrap());
                    (r.game.summary(), text)
                };
                group.bench_function("single", |b| b.iter(run));
                let complete = run_random(
                    tasks[0].spec.config.clone(),
                    tasks[0].spec.policy_seed,
                    tasks[0].spec.max_steps,
                )
                .unwrap();
                assert!(complete.anomaly.is_none());
                let game = Replay::load(&complete.game.record().unwrap())
                    .unwrap()
                    .at(30.min(complete.game.position()))
                    .unwrap();
                group.bench_function("clone", |b| b.iter(|| game.clone()));
                group.bench_function("fork", |b| b.iter(|| game.fork()));
                group.bench_function("observe", |b| b.iter(|| game.observe(Seat(0)).unwrap()));
                for workers in [1, workload::PARALLEL_WORKERS] {
                    group.bench_function(format!("batch{workers}"), |b| {
                        b.iter(|| {
                            let result = run_batch(tasks.clone(), workers, mode).unwrap();
                            assert!(result.anomalies.is_empty());
                            assert_eq!(result.results.len(), batch_games);
                            result
                        })
                    });
                }
            }
        }
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(10)
        .warm_up_time(Duration::from_millis(100))
        .measurement_time(Duration::from_millis(500))
        .nresamples(10000);
    targets = benchmarks
}
criterion_main!(benches);
