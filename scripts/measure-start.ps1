# Times how long the release build takes to show its window, and its memory after that. The
# settings and notes of the user are not touched.
# Usage: scripts/measure-start.ps1 [-Notes 40] [file ...]
param([int]$Notes = 0, [Parameter(ValueFromRemainingArguments)][string[]]$Open)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$data = Join-Path ([System.IO.Path]::GetTempPath()) "notepadp2-measure-$PID"
New-Item -ItemType Directory $data | Out-Null
# The app takes texts that its list of tabs does not have for notes.
$session = New-Item -ItemType Directory (Join-Path $data 'NotepadP2\session')
for ($i = 1; $i -le $Notes; $i++) { Set-Content "$session\$i-$i.txt" ("Note $i`n" + "Some text of this note.`n" * 400) }
$saved = $env:APPDATA
try {
    $env:APPDATA = $data
    $files = @($Open | Where-Object { $_ } | ForEach-Object { '"' + (Resolve-Path $_) + '"' })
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
