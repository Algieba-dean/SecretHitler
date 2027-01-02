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

Invoke-Step 'lf endings' {
    $textExts = @('.rs', '.py', '.pyi', '.toml', '.md', '.ps1', '.yml', '.yaml', '.json', '.cfg', '.ini', '.txt')
    $crlfFiles = @()
    $roots = @('crates', 'packages', 'tests', 'examples', 'scripts', 'docs')
    $candidates = @()
    foreach ($root in $roots) {
        if (Test-Path $root) {
            $candidates += Get-ChildItem -Path $root -Recurse -File | Where-Object {
                $_.FullName -notmatch '[\\/](target|\.venv|__pycache__|\.pytest_cache|\.ruff_cache)[\\/]' -and
                ($textExts -contains $_.Extension.ToLowerInvariant())
            }
        }
    }
    $candidates += Get-ChildItem -Path . -File | Where-Object {
        $textExts -contains $_.Extension.ToLowerInvariant() -or $_.Name -in @('.gitattributes', '.gitignore')
    }
    if (Test-Path '.github') {
        $candidates += Get-ChildItem -Path '.github' -Recurse -File | Where-Object {
            $textExts -contains $_.Extension.ToLowerInvariant()
        }
    }
    foreach ($file in ($candidates | Sort-Object FullName -Unique)) {
        $bytes = [System.IO.File]::ReadAllBytes($file.FullName)
        for ($i = 0; $i -lt ($bytes.Length - 1); $i++) {
            if ($bytes[$i] -eq 13 -and $bytes[$i + 1] -eq 10) {
                $crlfFiles += $file.FullName
                break
            }
        }
    }
    if ($crlfFiles.Count -gt 0) {
        Write-Output "CRLF line endings found:"
        $crlfFiles | ForEach-Object { Write-Output "  $_" }
        $global:LASTEXITCODE = 1
    } else {
        $global:LASTEXITCODE = 0
    }
}
Invoke-Step 'python import smoke' { uv run --locked python -c "from game_python import new_game; import research; new_game(5)" }
Invoke-Step 'python demo smoke' { uv run --locked python examples/group_b_demo.py }
Invoke-Step 'ruff check' { uv run --locked ruff check tests/python game_python.pyi examples packages/research }
Invoke-Step 'ruff format' { uv run --locked ruff format --check tests/python game_python.pyi examples packages/research }
Invoke-Step 'pyright' { uv run --locked pyright }
Invoke-Step 'pytest' { uv run --locked pytest @pytestArgs }
