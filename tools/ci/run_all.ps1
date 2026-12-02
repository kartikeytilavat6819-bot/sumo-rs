# Pre-push checks: Python syntax, bridge unit tests, vissim_w74 Rust tests.
# Usage (from anywhere): powershell -ExecutionPolicy Bypass -File tools\ci\run_all.ps1
# Exits 0 only if every step passes.

$ErrorActionPreference = 'Continue'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $repo

$env:CARGO_TARGET_DIR = 'C:\Users\karti\sumo-rs-target'
$env:CARGO_BUILD_JOBS = '8'

$results = [ordered]@{}
$start = Get-Date

function Invoke-Step([string]$name, [scriptblock]$body) {
    Write-Host "`n=== $name ===" -ForegroundColor Cyan
    $t = Get-Date
    & $body
    $ok = ($LASTEXITCODE -eq 0)
    $secs = [int]((Get-Date) - $t).TotalSeconds
    $script:results[$name] = @{ Ok = $ok; Secs = $secs }
}

Invoke-Step 'py_compile tools/**/*.py' {
    # Batches of 100 keep each call under the Windows command-line limit.
    # (Piping names to "py_compile -" breaks: PowerShell 5.1 prefixes stdin with a BOM.)
    $files = @(Get-ChildItem -Path tools -Recurse -Filter *.py -File | ForEach-Object { $_.FullName })
    $rc = 0
    for ($i = 0; $i -lt $files.Count; $i += 100) {
        $last = [Math]::Min($i + 99, $files.Count - 1)
        python -m py_compile $files[$i..$last]
        if ($LASTEXITCODE -ne 0) { $rc = $LASTEXITCODE }
    }
    Write-Host "$($files.Count) files checked"
    $global:LASTEXITCODE = $rc
}

Invoke-Step 'unittest tools/sumo_bridge/tests' {
    python -m unittest discover -s tools/sumo_bridge/tests
}

Invoke-Step 'cargo test -p vissim_w74' {
    cargo test -p vissim_w74
}

Invoke-Step 'cargo test -p sumo_core vissim_w74' {
    cargo test -p sumo_core vissim_w74
}

Write-Host "`n=== Summary ===" -ForegroundColor Cyan
$failed = 0
foreach ($name in $results.Keys) {
    $r = $results[$name]
    if ($r.Ok) { $tag = 'PASS'; $color = 'Green' } else { $tag = 'FAIL'; $color = 'Red'; $failed++ }
    Write-Host ("{0}  {1}  ({2}s)" -f $tag, $name, $r.Secs) -ForegroundColor $color
}
$total = [int]((Get-Date) - $start).TotalSeconds
Write-Host ("Total: {0}s, {1} of {2} steps failed" -f $total, $failed, $results.Count)

if ($failed -gt 0) { exit 1 }
exit 0
