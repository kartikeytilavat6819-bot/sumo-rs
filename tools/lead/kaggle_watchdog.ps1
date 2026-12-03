# Called every loop by tools/lead/autogate.sh: a Kaggle dataset upload that hangs blocks the whole dispatcher
# (2026-11-22: one `kaggle datasets version` hung 80 min while 4 Kaggle workers sat idle). Kill uploads older than 50 min (normal ones take up to ~35);
# the dispatcher treats it as a failed push and moves on.
Get-CimInstance Win32_Process -Filter "Name='python.exe'" |
    Where-Object { $_.CommandLine -match 'kaggle\s+(datasets|kernels)\s+(version|create|push)' -and ((Get-Date) - $_.CreationDate).TotalMinutes -gt 50 } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue; "kaggle watchdog: killed hung upload pid $($_.ProcessId) ($([int]((Get-Date) - $_.CreationDate).TotalMinutes) min)" }
