use crate::{Anomaly, run_random};
use game_core::{Config, Error, Summary};
use serde::Serialize;
use std::{collections::BTreeMap, thread};

#[derive(Clone, Serialize)]
pub struct RunSpec {
    #[serde(flatten)]
    pub config: Config,
    pub policy_seed: Option<u64>,
    pub max_steps: usize,
}

#[derive(Clone)]
pub struct Task {
    pub id: String,
    pub spec: RunSpec,
}

impl Task {
    pub fn new(
        id: impl Into<String>,
        config: Config,
        policy_seed: Option<u64>,
        max_steps: usize,
    ) -> Self {
        Self {
            id: id.into(),
            spec: RunSpec {
                config,
                policy_seed,
                max_steps,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecordMode {
    Summary,
    Full,
}

#[derive(Serialize)]
pub struct Completed {
    pub summary: Summary,
    pub seed: u64,
    pub policy_seed: u64,
    pub record_ref: Option<String>,
}

#[derive(Default, Serialize)]
pub struct Batch {
    pub anomalies: BTreeMap<String, Failure>,
    pub results: BTreeMap<String, Completed>,
    pub records: BTreeMap<String, String>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Failure {
    Interrupted(Anomaly),
    Rejected {
        #[serde(flatten)]
        spec: RunSpec,
        actual: String,
    },
}

#[derive(Debug)]
pub enum BatchError {
    Workers,
    DuplicateId,
}

impl Batch {
    fn play(&mut self, task: &Task, mode: RecordMode) -> Result<(), Error> {
        let run = run_random(
            task.spec.config.clone(),
            task.spec.policy_seed,
            task.spec.max_steps,
        )?;
        if let Some(anomaly) = run.anomaly {
            self.anomalies
                .insert(task.id.clone(), Failure::Interrupted(anomaly));
            return Ok(());
        }
        let record_ref = if mode == RecordMode::Full {
            let text = run.game.record().map_err(|_| Error::Record)?;
            self.records.insert(task.id.clone(), text);
            Some(task.id.clone())
        } else {
            None
        };
        self.results.insert(
            task.id.clone(),
            Completed {
                summary: run.game.summary(),
                seed: run.game.seed(),
                policy_seed: run.policy_seed,
                record_ref,
            },
        );
        Ok(())
    }
}

pub fn run_batch(tasks: Vec<Task>, workers: usize, mode: RecordMode) -> Result<Batch, BatchError> {
    if workers == 0 {
        return Err(BatchError::Workers);
    }
    let mut ids = std::collections::HashSet::new();
    if tasks.iter().any(|task| !ids.insert(&task.id)) {
        return Err(BatchError::DuplicateId);
    }
    let workers = workers.min(tasks.len());
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for start in 0..workers {
            let assigned = tasks.iter().skip(start).step_by(workers);
            handles.push(
                thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        let mut batch = Batch::default();
                        for task in assigned {
                            if let Err(error) = batch.play(task, mode) {
                                batch.anomalies.insert(
                                    task.id.clone(),
                                    Failure::Rejected {
                                        spec: task.spec.clone(),
                                        actual: format!("{error:?}"),
                                    },
                                );
                            }
                        }
                        batch
                    })
                    .map_err(|_| BatchError::Workers)?,
            );
        }
        let mut combined = Batch::default();
        for handle in handles {
            let batch = handle.join().map_err(|_| BatchError::Workers)?;
            combined.anomalies.extend(batch.anomalies);
            combined.results.extend(batch.results);
            combined.records.extend(batch.records);
        }
        Ok(combined)
    })
}
