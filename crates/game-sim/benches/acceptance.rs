use criterion::{Criterion, criterion_group, criterion_main};
use game_core::{Config, Replay, Seat};
use game_sim::{DEFAULT_MAX_STEPS, RecordMode, Task, run_batch, run_random};
use std::time::Duration;

fn benchmarks(c: &mut Criterion) {
    for n in 5..=10 {
        let tasks: Vec<_> = (0..64)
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

        for (name, mode) in [("summary", RecordMode::Summary), ("full", RecordMode::Full)] {
            let mut group = c.benchmark_group(format!("{n}-{name}"));
            let run = || {
                let t = &tasks[0];
                let r = run_random(t.config.clone(), t.policy_seed, t.max_steps).unwrap();
                assert!(r.anomaly.is_none());
                let text = (mode == RecordMode::Full).then(|| r.game.record().unwrap());
                (r.game.summary(), text)
            };
            group.bench_function("single", |b| b.iter(run));
            let complete = run_random(
                tasks[0].config.clone(),
                tasks[0].policy_seed,
                DEFAULT_MAX_STEPS,
            )
            .unwrap();
            let game = Replay::load(&complete.game.record().unwrap())
                .unwrap()
                .at(30.min(complete.game.position()))
                .unwrap();
            group.bench_function("clone", |b| b.iter(|| game.clone()));
            group.bench_function("fork", |b| b.iter(|| game.fork()));
            group.bench_function("observe", |b| b.iter(|| game.observe(Seat(0)).unwrap()));
            for workers in [1, 4] {
                group.bench_function(format!("batch{workers}"), |b| {
                    b.iter(|| {
                        let result = run_batch(tasks.clone(), workers, mode).unwrap();
                        assert_eq!(result.results.len(), 64);
                        result
                    })
                });
            }
        }
    }
}

criterion_group! {
name=benches;
config=Criterion::default().sample_size(10).warm_up_time(Duration::from_millis(100)).measurement_time(Duration::from_millis(500)).nresamples(10000);
targets=benchmarks
}
criterion_main!(benches);
