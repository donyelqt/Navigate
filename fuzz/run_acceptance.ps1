param(
    [int]$Seconds = 3600,
    [string]$OutDir = (Join-Path $PSScriptRoot "artifacts")
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$fuzzDir = Join-Path $root "fuzz"
$targets = @("query_parse", "fingerprint", "search")

New-Item -ItemType Directory -Force $OutDir | Out-Null
$env:RUSTFLAGS = "-C link-arg=/include:main"

# cargo-fuzz's ASan/sancov link is not available on this Windows/MSVC host;
# these are the same cargo-fuzz target sources and the libFuzzer engine.
# Build each target directly and run it with coverage-less libFuzzer.
foreach ($target in $targets) {
    cargo build --release --bin $target --manifest-path (Join-Path $fuzzDir "Cargo.toml")
    if ($LASTEXITCODE -ne 0) { throw "build failed: $target" }
}

$working = Join-Path $OutDir "corpus"
New-Item -ItemType Directory -Force $working | Out-Null
foreach ($target in $targets) {
    $dest = Join-Path $working $target
    New-Item -ItemType Directory -Force $dest | Out-Null
    Copy-Item (Join-Path $fuzzDir "corpus/$target/*") $dest -Force
}

$processes = @()
$started = Get-Date
for ($i = 0; $i -lt $targets.Count; $i++) {
    $target = $targets[$i]
    $log = Join-Path $OutDir "$target.log"
    $artifactDir = Join-Path $OutDir $target
    New-Item -ItemType Directory -Force $artifactDir | Out-Null
    $arguments = @(
        "-max_total_time=$Seconds",
        "-timeout=30",
        "-rss_limit_mb=2048",
        "-artifact_prefix=$artifactDir/",
        (Join-Path $working $target)
    )
    $processes += Start-Process `
        -FilePath (Join-Path $fuzzDir "target/release/$target.exe") `
        -ArgumentList $arguments `
        -RedirectStandardOutput $log `
        -RedirectStandardError "$log.err" `
        -PassThru
}

$processes | Wait-Process
$finished = Get-Date
$wall = ($finished - $started).TotalSeconds

$summary = @()
$summary += "window_seconds=$Seconds"
$summary += "wall_clock_seconds=$([int]$wall)"
$summary += "runner=libfuzzer-direct (cargo-fuzz targets; ASan/sancov link unavailable on Windows/MSVC)"
foreach ($target in $targets) {
    $process = $processes[$targets.IndexOf($target)]
    $exit = if ($process) { $process.ExitCode } else { -1 }
    $exec = "unknown"
    $log = Join-Path $OutDir "$target.log"
    $err = "$log.err"
    foreach ($candidate in @($log, $err)) {
        if (Test-Path $candidate) {
            $line = Get-Content $candidate -Tail 50 | Select-String -Pattern "Done (\d+) runs" | Select-Object -Last 1
            if ($line) { $exec = $line.Matches[0].Groups[1].Value; break }
        }
    }
    $summary += "$target exit=$exit execs=$exec"
}
$summary | Set-Content -Path (Join-Path $OutDir "summary.txt") -Encoding utf8
$summary | ForEach-Object { Write-Output $_ }

if ($wall -lt ($Seconds - 120)) {
    Write-Output "warning: wall clock materially below the requested window"
}
$failed = $false
for ($i = 0; $i -lt $processes.Count; $i++) {
    if ($processes[$i].ExitCode -ne 0) {
        $failed = $true
    }
}
if ($failed) {
    exit 1
}