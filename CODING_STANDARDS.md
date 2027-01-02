# Coding Standards

Review-only judgement calls for `code-review`. Mechanical checks (formatting, Clippy disallowed RNG APIs, Ruff lint/bugbear/complexity/statement-count, Pyright, LF endings, `.pyi` runtime contracts, demo smoke) are enforced by `scripts/check.ps1`, `.gitattributes`, `pyproject.toml`, and `crates/game-core/clippy.toml` — do not duplicate them here.

Architecture and terminology live in [docs/adr/](docs/adr/) and [GLOSSARY.md](GLOSSARY.md).

## Rust (`game-core`, `game-sim`)

- **Authoritative `Game` state only**: keep `Game` free of `#[serde(skip)]` transient replay or test flags. Pass per-call shuffle or replay inputs explicitly through method parameters (for example, `ShuffleSource`).
- **Cohesive modules & exhaustive dispatch**: organize `game-core` by domain concern with one `impl Game` block per module. Prefer exhaustive `match self.public.phase` over order-sensitive `if` cascades.
- **No implicit randomness in core**: `game-core` accepts explicit seeds and recorded shuffles only; caller layers (`game-sim`, `game-python`) generate fresh seeds when omitted.
- **Minimal error & diagnostic types**: prefer typed enums (such as `AnomalyCause`) over string-encoded causes when tests or callers branch on the reason.

## Python Bindings (`game-python`, `game_python.pyi`)

- **Strict input boundary**: accept only plain Python types via `cast_exact` and raise `ValueError("InvalidInput")` for malformed types or subclasses consistently across every public entry point.
- **Preserve diagnostics**: forward core error names and position metadata (such as `record position N` and `snapshot position N`) without collapsing them into generic errors.
- **Contract parity**: keep `game_python.pyi` `Literal` and `| None` annotations aligned with runtime PyO3 signatures.

## Research Package (`packages/research`)

- **Decouple from core internals**: consume public record and observation contracts only; avoid hardcoding private Rust serde paths or duplicating rule tables where authoritative replay transitions already provide the state.
- **Cohesive analyzers**: separate record parsing/state tracking from individual metric families instead of building monolithic single-function analyzers.
- **End-to-end contract parity**: preserve explicit `not_applicable` semantics (distinct from `0.0`) and keep every metric family consistent across per-game reports, batch aggregations, and flat-row exports.

## Tests & Benchmarks

- **Single source for shared fixtures**: place reusable Python binding test helpers and board builders in `tests/python/helpers.py`, research-package fixtures under `packages/research/tests/`, and shared benchmark task sets in `crates/game-sim/benches/workload.rs`. Keep `examples/` standalone and runnable without importing `tests/`.
- **Direct dispatch in tests**: parametrize over function objects rather than `globals()` string lookup.
