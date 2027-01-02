param(
    [switch]$CoreOnly,
    [switch]$SkipBuild,
    [switch]$VerboseOutput
)

$ErrorActionPreference = 'Stop'

function Invoke-Step {
    param(
        [string]$Name,
        [scriptblock]$Command
    )
    Write-Output "==> $Name"
    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "Step failed ($LASTEXITCODE): $Name"
    }
}

$cargoTestArgs = @('--locked')
$pytestArgs = @()
if (-not $VerboseOutput) {
    $cargoTestArgs += '--quiet'
    $pytestArgs += '-q'
}

if ($CoreOnly) {
    Invoke-Step 'cargo fmt (game-core)' { cargo fmt -p game-core --check }
    Invoke-Step 'cargo clippy (game-core)' { cargo clippy -p game-core --locked --all-targets -- -D warnings }
    Invoke-Step 'cargo test (game-core)' { cargo test -p game-core @cargoTestArgs }
    exit 0
}

Invoke-Step 'cargo fmt (workspace)' { cargo fmt --all --check }
Invoke-Step 'cargo clippy (workspace)' { cargo clippy --workspace --locked --all-targets -- -D warnings }
Invoke-Step 'cargo test (workspace)' { cargo test --workspace @cargoTestArgs }

if (-not $SkipBuild) {
    Invoke-Step 'uv sync (game-python)' { uv sync --locked --reinstall-package game-python }
}

Invoke-Step 'python import smoke' { uv run --locked python -c "from game_python import new_game; new_game(5)" }
Invoke-Step 'ruff check' { uv run --locked ruff check tests/python game_python.pyi examples packages/research }
Invoke-Step 'ruff format' { uv run --locked ruff format --check tests/python game_python.pyi examples packages/research }
Invoke-Step 'pyright' { uv run --locked pyright }
Invoke-Step 'pytest' { uv run --locked pytest @pytestArgs }
