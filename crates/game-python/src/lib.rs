use game_core::{Config, Error, Game};
use pyo3::types::{PyBool, PyDict, PyInt, PyList, PyString};
use pyo3::{exceptions::PyValueError, prelude::*};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

fn error(e: Error) -> PyErr {
    PyValueError::new_err(format!("{e:?}"))
}

fn to_py_value(py: Python<'_>, value: impl Serialize) -> PyResult<Py<PyAny>> {
    let json = serde_json::to_string(&value).map_err(|_| PyValueError::new_err("Serialization"))?;
    Ok(py.import("json")?.call_method1("loads", (json,))?.unbind())
}

#[pyclass(name = "Game", module = "game_python")]
struct Controller(Game);

fn invalid() -> PyErr {
    PyValueError::new_err("InvalidInput")
}

// Only accept plain Python data. Never coerce bool or call a foreign __index__.
fn py_to_json(value: &Bound<'_, PyAny>, depth: usize) -> PyResult<Value> {
    if depth == 0 {
        return Err(invalid());
    }
    if value.is_none() {
        return Ok(Value::Null);
    }
    if let Ok(b) = value.cast_exact::<PyBool>() {
        return Ok(Value::Bool(b.is_true()));
    }
    if let Ok(n) = value.cast_exact::<PyInt>() {
        return n
            .extract::<u64>()
            .map(Value::from)
            .or_else(|_| n.extract::<i64>().map(Value::from))
            .map_err(|_| invalid());
    }
    if let Ok(s) = value.cast_exact::<PyString>() {
        return s
            .extract::<String>()
            .map(Value::from)
            .map_err(|_| invalid());
    }
    if let Ok(list) = value.cast_exact::<PyList>() {
        return list
            .iter()
            .map(|v| py_to_json(&v, depth - 1))
            .collect::<PyResult<_>>()
            .map(Value::Array);
    }
    if let Ok(dict) = value.cast_exact::<PyDict>() {
        let mut map = serde_json::Map::new();
        for (k, v) in dict {
            let key = k
                .cast_exact::<PyString>()
                .map_err(|_| invalid())?
                .extract::<String>()
                .map_err(|_| invalid())?;
            map.insert(key, py_to_json(&v, depth - 1)?);
        }
        return Ok(Value::Object(map));
    }
    Err(invalid())
}

// Serde also accepts positional structs, unknown fields and alternate enum
// encodings. Require the exact representation emitted by legal_actions.
fn decode<T: DeserializeOwned + Serialize>(raw: Value) -> PyResult<T> {
    let result: T = serde_json::from_value(raw.clone()).map_err(|_| invalid())?;
    if serde_json::to_value(&result).map_err(|_| invalid())? != raw {
        return Err(invalid());
    }
    Ok(result)
}

fn decode_py<T: DeserializeOwned + Serialize>(value: &Bound<'_, PyAny>) -> PyResult<T> {
    decode(py_to_json(value, 16)?)
}

fn config_from_fields(players: u8, fields: serde_json::Map<String, Value>) -> PyResult<Config> {
    let mut config = serde_json::to_value(Config::new(players)).map_err(|_| invalid())?;
    for (key, value) in fields {
        if key == "players" {
            return Err(invalid());
        }
        // Group A Config omits protocol when None; strip explicit null so decode round-trips.
        if key == "protocol" && value.is_null() {
            continue;
        }
        config[key] = value;
    }
    decode(config)
}

fn configuration(
    players: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<Config> {
    let count: u8 = decode_py(players)?;
    let fields = match options {
        Some(options) => {
            let Value::Object(fields) = py_to_json(options, 16)? else {
                return Err(invalid());
            };
            fields
        }
        None => serde_json::Map::new(),
    };
    config_from_fields(count, fields)
}

#[pyfunction]
#[pyo3(signature=(players, **options))]
fn new_game(
    players: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<Controller> {
    let mut config = configuration(players, options)?;
    config.seed = Some(game_sim::resolve_seed(config.seed).map_err(error)?);
    game_core::new_game(config).map(Controller).map_err(error)
}

#[pyfunction]
fn restore(snapshot: &Bound<'_, PyAny>) -> PyResult<Controller> {
    let checked = serde_json::from_value(py_to_json(snapshot, 32)?)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(Controller(Game::restore(&checked)))
}

#[pymethods]
impl Controller {
    fn summary(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.summary())
    }

    fn record(&self) -> PyResult<String> {
        self.0.record().map_err(replay_error)
    }

    fn snapshot(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.snapshot())
    }

    fn fork(&self) -> Self {
        Self(self.0.fork())
    }

    fn position(&self) -> usize {
        self.0.position()
    }

    fn is_terminal(&self) -> bool {
        self.0.is_terminal()
    }

    fn outcome(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.outcome())
    }

    fn policies(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.policies())
    }

    fn shuffles(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.shuffles())
    }

    fn seed(&self) -> u64 {
        self.0.seed()
    }

    fn opening(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.opening())
    }

    fn legal_actions(&self, py: Python<'_>, seat: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.legal_actions(decode_py(seat)?).map_err(error)?)
    }

    fn step_with_shuffle(
        &mut self,
        py: Python<'_>,
        seat: &Bound<'_, PyAny>,
        action: &Bound<'_, PyAny>,
        order: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        to_py_value(
            py,
            self.0
                .step_with_shuffle(decode_py(seat)?, decode_py(action)?, decode_py(order)?)
                .map_err(error)?,
        )
    }

    fn step(
        &mut self,
        py: Python<'_>,
        seat: &Bound<'_, PyAny>,
        action: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        to_py_value(
            py,
            self.0
                .step(decode_py(seat)?, decode_py(action)?)
                .map_err(error)?,
        )
    }

    fn observe(&self, py: Python<'_>, seat: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        to_py_value(py, self.0.observe(decode_py(seat)?).map_err(error)?)
    }
}

fn replay_error(e: game_core::ReplayError) -> PyErr {
    PyValueError::new_err(e.to_string())
}

#[pyclass(module = "game_python", frozen)]
struct Replay(game_core::Replay);

#[pyfunction]
fn load_record(text: &Bound<'_, PyAny>) -> PyResult<Replay> {
    let raw = text
        .cast_exact::<PyString>()
        .map_err(|_| invalid())?
        .extract::<String>()
        .map_err(|_| invalid())?;
    game_core::Replay::load(&raw)
        .map(Replay)
        .map_err(replay_error)
}

#[pymethods]
impl Replay {
    fn position(&self) -> usize {
        self.0.position()
    }

    fn at(&self, position: &Bound<'_, PyAny>) -> PyResult<Controller> {
        self.0
            .at(decode_py(position)?)
            .map(Controller)
            .map_err(replay_error)
    }

    #[pyo3(name = "from_start")]
    fn replay_from_start(&self, position: &Bound<'_, PyAny>) -> PyResult<Controller> {
        self.0
            .from_start(decode_py(position)?)
            .map(Controller)
            .map_err(replay_error)
    }
}

#[pymodule]
fn game_python(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_batch, module)?)?;
    module.add_class::<Replay>()?;
    module.add_function(wrap_pyfunction!(run_random, module)?)?;
    module.add_function(wrap_pyfunction!(load_record, module)?)?;
    module.add_class::<Controller>()?;
    module.add_function(wrap_pyfunction!(restore, module)?)?;
    module.add_function(wrap_pyfunction!(new_game, module)?)
}

fn batch_task(id: String, raw: &Bound<'_, PyAny>) -> PyResult<game_sim::Task> {
    let dict = raw.cast_exact::<PyDict>().map_err(|_| invalid())?;
    let mut fields = match py_to_json(dict, 16)? {
        Value::Object(map) => map,
        _ => return Err(invalid()),
    };
    let players = fields.remove("players").ok_or_else(invalid)?;
    let policy_seed = match fields.remove("policy_seed") {
        Some(v) => decode(v)?,
        None => None,
    };
    let raw_max_steps = match fields.remove("max_steps") {
        Some(v) => decode::<Option<usize>>(v)?,
        None => None,
    };
    let config = config_from_fields(decode(players)?, fields)?;
    let max_steps = raw_max_steps.unwrap_or_else(|| game_sim::default_max_steps(config.group));
    Ok(game_sim::Task::new(id, config, policy_seed, max_steps))
}

#[pyfunction]
#[pyo3(signature=(tasks=None, *, players=None, games=None, workers=None, **options))]
fn run_batch(
    py: Python<'_>,
    tasks: Option<&Bound<'_, PyAny>>,
    players: Option<&Bound<'_, PyAny>>,
    games: Option<&Bound<'_, PyAny>>,
    workers: Option<&Bound<'_, PyAny>>,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<Py<PyAny>> {
    let mut opt_fields = match options {
        None => serde_json::Map::new(),
        Some(opts) => {
            let Value::Object(fields) = py_to_json(opts, 16)? else {
                return Err(invalid());
            };
            fields
        }
    };
    let mode_str = match opt_fields.remove("mode") {
        Some(Value::String(s)) => s,
        None => "summary".to_string(),
        _ => return Err(invalid()),
    };
    let mode = match mode_str.as_str() {
        "summary" => game_sim::RecordMode::Summary,
        "full" => game_sim::RecordMode::Full,
        _ => return Err(invalid()),
    };
    let jobs = match (tasks, players, games) {
        (Some(tasks), None, None) => {
            if !opt_fields.is_empty() {
                return Err(invalid());
            }
            tasks
                .cast_exact::<PyDict>()
                .map_err(|_| invalid())?
                .iter()
                .map(|(id, raw)| batch_task(decode_py(&id)?, &raw))
                .collect::<PyResult<Vec<_>>>()?
        }
        (None, Some(players), Some(games)) => {
            let count: u32 = decode_py(games)?;
            let players: u8 = decode_py(players)?;
            let mut cfg_fields = serde_json::Map::new();
            for key in ["group", "protocol"] {
                if let Some(value) = opt_fields.remove(key) {
                    cfg_fields.insert(key.to_string(), value);
                }
            }
            if !opt_fields.is_empty() {
                return Err(invalid());
            }
            let config = config_from_fields(players, cfg_fields)?;
            let max_steps = game_sim::default_max_steps(config.group);
            (0..count)
                .map(|id| game_sim::Task::new(id.to_string(), config.clone(), None, max_steps))
                .collect()
        }
        _ => return Err(invalid()),
    };
    let workers = workers.map(decode_py).transpose()?.flatten().unwrap_or(1);
    let batch = py
        .detach(move || game_sim::run_batch(jobs, workers, mode))
        .map_err(|error| PyValueError::new_err(format!("{error:?}")))?;
    to_py_value(py, batch)
}

#[pyfunction]
#[pyo3(signature=(players, *, policy_seed=None, max_steps=None, **options))]
fn run_random(
    py: Python<'_>,
    players: &Bound<'_, PyAny>,
    policy_seed: Option<&Bound<'_, PyAny>>,
    max_steps: Option<&Bound<'_, PyAny>>,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<(Controller, u64, Py<PyAny>)> {
    let config = configuration(players, options)?;
    let limit = max_steps
        .map(decode_py)
        .transpose()?
        .flatten()
        .unwrap_or_else(|| game_sim::default_max_steps(config.group));
    let run = game_sim::run_random(
        config,
        policy_seed.map(decode_py).transpose()?.flatten(),
        limit,
    )
    .map_err(error)?;
    Ok((
        Controller(run.game),
        run.policy_seed,
        to_py_value(py, run.anomaly)?,
    ))
}
