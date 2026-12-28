$ErrorActionPreference = 'Stop'
# Builds the NotepadP2 setup wizard: a release build of notepadp2.exe, packed by Inno Setup 6.7
# from installer/notepadp2.iss into target\installer\NotepadP2-setup-<version>.exe.
# Needs Inno Setup 6.7 or later: winget install --id JRSoftware.InnoSetup --scope user
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$iscc = (Get-Command iscc -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw 'Inno Setup 6 is not installed. Run: winget install --id JRSoftware.InnoSetup --scope user' }

# Puts Microsoft's C++ runtime into the exe. Without it, NotepadP2 does not start on a PC where no
# other program has installed VCRUNTIME140.dll. A folder of its own keeps the other builds.
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --target x86_64-pc-windows-msvc
if ($LASTEXITCODE) { throw 'cargo build --release failed' }

# The licenses of the crates and fonts in the exe. Most of them must go with every copy.
$licenses = "$root\target\THIRD-PARTY-LICENSES.txt"
$crates = cargo tree --locked --target x86_64-pc-windows-msvc --edges normal --prefix none --no-dedupe --format '{p}|{l}|{r}' |
    Sort-Object -Unique | Where-Object { $_ -notlike 'notepadp2 *' }
if ($LASTEXITCODE -or -not $crates) { throw 'cargo tree failed' }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$texts = foreach ($crate in $crates) {
    $package, $license, $source = $crate -split '\|'
    $name, $number = ($package -split ' ')[0, 1]
    $folder = Get-Item "$cargoHome\registry\src\*\$name-$($number.TrimStart('v'))" | Select-Object -First 1
    if (-not $folder) { throw "The source of $package is missing" }
    "$('=' * 80)`r`n$name $number`r`nLicense: $license`r`n$source`r`n"
    Get-ChildItem $folder, "$folder\fonts" -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match 'licen[sc]e|copying|notice' -or ($_.Directory.Name -eq 'fonts' -and $_.Extension -eq '.txt') } |
        ForEach-Object { "--- $($_.Name)`r`n`r`n$([IO.File]::ReadAllText($_.FullName) -replace '\r?\n', "`r`n")`r`n" }
}
[IO.File]::WriteAllText($licenses, "NotepadP2 contains the software and fonts below.`r`n`r`n" + ($texts -join "`r`n"))

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
& $iscc /Qp "/DAppVersion=$version" installer\notepadp2.iss
if ($LASTEXITCODE) { throw 'Inno Setup could not build the installer' }
Write-Host "Wrote $root\target\installer\NotepadP2-setup-$version.exe"
