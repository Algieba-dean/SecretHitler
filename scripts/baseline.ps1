param(
    [switch]$VerboseBench
)

$ErrorActionPreference = 'Stop'
$Workers = 4

cargo build --locked --release -p game-sim --example working_set
if ($LASTEXITCODE) { throw 'failed to build working_set' }

if ($VerboseBench) {
    cargo bench --locked -p game-sim --bench acceptance
    if ($LASTEXITCODE) { throw 'failed to run Criterion' }
} else {
    $logDir = 'target/criterion'
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    $logFile = Join-Path $logDir 'bench.log'
    $prevPref = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & cargo bench --locked -p game-sim --bench acceptance *> $logFile
        $benchExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevPref
    }
    if ($benchExit) {
        Get-Content -Tail 60 $logFile | Write-Output
        throw "failed to run Criterion (see $logFile)"
    }
}

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1)
$os = (Get-CimInstance Win32_OperatingSystem)
$ramGb = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
$rustc = (rustc --version)
$cargo = (cargo --version)

Write-Output '# Environment'
Write-Output "- OS: $($os.Caption) ($($os.Version))"
Write-Output "- CPU: $($cpu.Name) ($($cpu.NumberOfCores) cores / $($cpu.NumberOfLogicalProcessors) logical)"
Write-Output "- RAM: $ramGb GiB"
Write-Output "- Rust: $rustc / $cargo"
Write-Output '- Criterion: sample_size=10, warm_up_time=100ms, measurement_time=500ms, nresamples=10000'
Write-Output "- Batch: 64 games (seeds 31..95, policy_seeds 117..181), workers=1 vs workers=$Workers"
Write-Output ''
Write-Output '| n | mode | single (us) | actions (64g) | w1 games/s | w1 actions/s | w4 games/s | w4 actions/s | eff (%) | clone (ns) | fork (ns) | observe (ns) | peak WS (MiB) |'
Write-Output '|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|'

foreach ($n in 5..10) {
    foreach ($mode in 'summary','full') {
        $times = @{}
        foreach ($metric in 'single','clone','fork','observe','batch1',"batch$Workers") {
            $file = "target/criterion/$n-$mode/$metric/new/estimates.json"
            $times[$metric] = (Get-Content -Raw $file | ConvertFrom-Json).median.point_estimate
        }
        $info = [Diagnostics.ProcessStartInfo]::new(
            "$PWD/target/release/examples/working_set.exe", "$n $mode")
        $info.UseShellExecute = $false
        $info.RedirectStandardInput = $true
        $info.RedirectStandardOutput = $true
        $process = [Diagnostics.Process]::Start($info)
        try {
            $parts = $process.StandardOutput.ReadLine().Split(' ')
            $games = [int]$parts[0]
            $steps = [int]$parts[1]
            $peak = $process.PeakWorkingSet64 / 1MB
            $process.StandardInput.Close()
            $process.WaitForExit()
            if ($process.ExitCode -or !$steps -or !$games) { throw 'failed to measure memory' }
        } finally {
            $process.Dispose()
        }
        $one = 1e9 / $times.batch1
        $parallel = 1e9 / $times["batch$Workers"]
        $efficiencyPct = 100.0 * ($parallel / $one) / $Workers
        '| {0} | {1} | {2:F1} | {3} | {4:F0} | {5:F0} | {6:F0} | {7:F0} | {8:F1}% | {9:F0} | {10:F0} | {11:F0} | {12:F2} |' -f (
            $n, $mode, ($times.single / 1000), $steps, ($games*$one), ($steps*$one),
            ($games*$parallel), ($steps*$parallel), $efficiencyPct,
            $times.clone, $times.fork, $times.observe, $peak)
    }
}
