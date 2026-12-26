$ErrorActionPreference = 'Stop'
# Times how long the release build takes to show its window, and its memory after that. The
# settings and notes of the user are not touched. Usage: scripts/measure-start.ps1 [file ...]
$root = Split-Path $PSScriptRoot -Parent
$data = Join-Path ([System.IO.Path]::GetTempPath()) "notepadp2-measure-$PID"
New-Item -ItemType Directory $data | Out-Null
$saved = $env:APPDATA
try {
    $env:APPDATA = $data
    $files = @($args | ForEach-Object { '"' + (Resolve-Path $_) + '"' })
    foreach ($run in 1..5) {
        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        $start = @{ FilePath = "$root\target\release\notepadp2.exe"; PassThru = $true }
        if ($files) { $start.ArgumentList = $files }
        $app = Start-Process @start
        while (-not $app.HasExited -and $app.MainWindowHandle -eq 0) { Start-Sleep -Milliseconds 5; $app.Refresh() }
        $shown = $watch.ElapsedMilliseconds
        Start-Sleep -Milliseconds 700
        $app.Refresh()
        '{0} ms to the window, {1:n0} MB of memory' -f $shown, ($app.PrivateMemorySize64 / 1MB)
        Stop-Process -Id $app.Id
        $app.WaitForExit()
    }
} finally {
    $env:APPDATA = $saved
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
}
