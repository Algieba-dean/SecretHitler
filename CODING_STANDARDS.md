# Coding Standards

Review-only judgement calls for `code-review`. Mechanical checks (formatting, Clippy disallowed RNG APIs, Ruff, Pyright, LF endings, `.pyi` runtime contracts) are enforced by `scripts/check.ps1`, `.gitattributes`, and `crates/game-core/clippy.toml` — do not duplicate them here.

Architecture and terminology live in [docs/adr/](docs/adr/) and [GLOSSARY.md](GLOSSARY.md).

## Rust (`game-core`, `game-sim`)

- **Authoritative `Game` state only**: keep `Game` free of `#[serde(skip)]` transient replay or test flags. Pass per-call shuffle or replay inputs explicitly through method parameters (for example, `ShuffleSource`).
- **Cohesive modules & exhaustive dispatch**: organize `game-core` by domain concern (`election`, `legislation`, `executive`, `snapshot`, `replay`) with one `impl Game` block per module. Prefer exhaustive `match self.public.phase` over order-sensitive `if` cascades.
- **No implicit randomness in core**: `game-core` accepts explicit seeds and recorded shuffles only; caller layers (`game-sim`, `game-python`) generate fresh seeds when omitted.
- **Minimal error & diagnostic types**: prefer typed enums (such as `AnomalyCause`) over string-encoded causes when tests or callers branch on the reason.

## Python Bindings (`game-python`, `game_python.pyi`)

- **Strict input boundary**: accept only plain Python types via `cast_exact` and raise `ValueError("InvalidInput")` for malformed types or subclasses consistently across every public entry point.
- **Preserve diagnostics**: forward core error names and position metadata (such as `record position N` and `snapshot position N`) without collapsing them into generic errors.
- **Contract parity**: keep `game_python.pyi` `Literal` and `| None` annotations aligned with runtime PyO3 signatures.

## Tests & Benchmarks

- **Single source for shared fixtures**: place reusable Python test helpers and board builders in `tests/python/helpers.py`, and shared benchmark task sets in `crates/game-sim/benches/workload.rs`.
- **Direct dispatch in tests**: parametrize over function objects rather than `globals()` string lookup.
