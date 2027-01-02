use game_core::{Config, Error, Game};
use pyo3::types::{PyBool, PyDict, PyInt, PyList, PyString};
use pyo3::{exceptions::PyValueError, prelude::*};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

fn error(e: Error) -> PyErr {
    PyValueError::new_err(format!("{e:?}"))
}

fn output(py: Python<'_>, value: impl Serialize) -> PyResult<Py<PyAny>> {
    let json = serde_json::to_string(&value).map_err(|_| PyValueError::new_err("Serialization"))?;
    Ok(py.import("json")?.call_method1("loads", (json,))?.unbind())
}

#[pyclass(name = "Game", module = "game_python")]
struct Controller(Game);

fn invalid() -> PyErr {
    PyValueError::new_err("InvalidInput")
}

// Only accept plain Python data. Never coerce bool or call a foreign __index__.
fn data(value: &Bound<'_, PyAny>, depth: usize) -> PyResult<Value> {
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
        return n.extract::<u64>().map(Value::from).map_err(|_| invalid());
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
            .map(|v| data(&v, depth - 1))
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
            map.insert(key, data(&v, depth - 1)?);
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

fn input<T: DeserializeOwned + Serialize>(value: &Bound<'_, PyAny>) -> PyResult<T> {
    decode(data(value, 16)?)
}

fn configuration(
    players: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<Config> {
    let mut config = serde_json::to_value(Config::new(input(players)?)).map_err(|_| invalid())?;
    if let Some(options) = options {
        let Value::Object(fields) = data(options, 16)? else {
            return Err(invalid());
        };
        for (key, value) in fields {
            if key == "players" {
                return Err(invalid());
            }
            config[key] = value;
        }
    }
    decode(config)
}

#[pyfunction]
#[pyo3(signature=(players, **options))]
fn new_game(
    players: &Bound<'_, PyAny>,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<Controller> {
    game_core::new_game(configuration(players, options)?)
        .map(Controller)
        .map_err(error)
}
#[pyfunction]
fn restore(snapshot: &Bound<'_, PyAny>) -> PyResult<Controller> {
    let checked = serde_json::from_value(data(snapshot, 32)?).map_err(|_| invalid())?;
    Ok(Controller(Game::restore(&checked)))
}

#[pymethods]
impl Controller {
    fn summary(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        output(py, self.0.summary())
    }

    fn record(&self) -> PyResult<String> {
        self.0.record().map_err(replay_error)
    }

    fn snapshot(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        output(py, self.0.snapshot())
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
        output(py, self.0.outcome())
    }

    fn policies(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        output(py, self.0.policies())
    }

    fn shuffles(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        output(py, self.0.shuffles())
    }

    fn seed(&self) -> u64 {
        self.0.seed()
    }

    fn opening(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        output(py, self.0.opening())
    }

    fn legal_actions(&self, py: Python<'_>, seat: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        output(py, self.0.legal_actions(input(seat)?).map_err(error)?)
    }

    fn step_with_shuffle(
        &mut self,
        py: Python<'_>,
        seat: &Bound<'_, PyAny>,
        action: &Bound<'_, PyAny>,
        order: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        output(
            py,
            self.0
                .step_with_shuffle(input(seat)?, input(action)?, input(order)?)
                .map_err(error)?,
        )
    }

    fn step(
        &mut self,
        py: Python<'_>,
        seat: &Bound<'_, PyAny>,
        action: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        output(
            py,
            self.0.step(input(seat)?, input(action)?).map_err(error)?,
        )
    }

    fn observe(&self, py: Python<'_>, seat: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        output(py, self.0.observe(input(seat)?).map_err(error)?)
    }
}

fn replay_error(e: game_core::ReplayError) -> PyErr {
    PyValueError::new_err(e.to_string())
}

#[pyclass(module = "game_python", frozen)]
struct Replay(game_core::Replay);

#[pyfunction]
fn load_record(text: &str) -> PyResult<Replay> {
    game_core::Replay::load(text)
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
            .at(input(position)?)
            .map(Controller)
            .map_err(replay_error)
    }
    #[pyo3(name = "from_start")]
    fn replay_from_start(&self, position: &Bound<'_, PyAny>) -> PyResult<Controller> {
        self.0
            .from_start(input(position)?)
            .map(Controller)
            .map_err(replay_error)
    }
}

#[pymodule]
fn game_python(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Replay>()?;
    module.add_function(wrap_pyfunction!(run_random, module)?)?;
    module.add_function(wrap_pyfunction!(load_record, module)?)?;
    module.add_class::<Controller>()?;
    module.add_function(wrap_pyfunction!(restore, module)?)?;
    module.add_function(wrap_pyfunction!(new_game, module)?)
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
    let run = game_sim::run_random(
        configuration(players, options)?,
        policy_seed.map(input).transpose()?,
        max_steps
            .map(input)
            .transpose()?
            .unwrap_or(game_sim::DEFAULT_MAX_STEPS),
    )
    .map_err(error)?;
    Ok((
        Controller(run.game),
        run.policy_seed,
        output(py, run.anomaly)?,
    ))
}
