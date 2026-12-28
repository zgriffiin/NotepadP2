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
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$standard = [ordered]@{
    'Apache-2.0' = "$(rustc --print sysroot)\share\doc\rust\licenses\Apache-2.0.txt"
    'BSL-1.0' = "$cargoHome\registry\src\*\error-code-*\LICENSE"
}
$crates = @(cargo tree --locked --target x86_64-pc-windows-msvc --edges normal --prefix none --no-dedupe --format '{p}|{l}|{r}' |
    Sort-Object -Unique | Where-Object { $_ -notlike 'notepadp2 *' })
if ($LASTEXITCODE -or -not $crates) { throw 'cargo tree failed' }
$texts = foreach ($crate in @('Rust-standard-library|MIT OR Apache-2.0|https://github.com/rust-lang/rust') + $crates) {
    $package, $license, $source = $crate -split '\|'
    $files = @(); $authors = ''
    if ($package -match '^(\S+) v(\S+)') {
        $folder = Get-Item "$cargoHome\registry\src\*\$($Matches[1])-$($Matches[2])" | Select-Object -First 1
        if (-not $folder) { throw "The source of $package is missing" }
        $files = @(Get-ChildItem $folder -Recurse -File | Where-Object {
            $_.Extension -ne '.rs' -and ($_.Name -match 'licen[sc]e|copying|copyright|notice' -or ($_.Directory.Name -eq 'fonts' -and $_.Extension -eq '.txt')) })
        if ((Get-Content "$folder\Cargo.toml" -Raw -Encoding UTF8) -match '(?s)\nauthors = \[(.*?)\]') { $authors = "`r`nAuthors: " + ($Matches[1] -replace '["\r\n]' -replace ',\s*$').Trim() }
    }
    # Some packages name their license, but do not contain its text, or only a line that points to it.
    if (-not ($files | Select-String -Pattern 'as[ -]is|without warrant' -List)) {
        $id = $standard.Keys | Where-Object { $license.Contains($_) } | Select-Object -First 1
        if (-not $id) { throw "$package has no license text" }
        $text = Get-Item $standard[$id] | Select-Object -First 1
        if (-not $text) { throw "The text of $id is missing" }
        $files += $text
    }
    "$('=' * 80)`r`n$package`r`nLicense: $license$authors`r`n$source`r`n"
    foreach ($file in $files) { "--- $($file.Name)`r`n`r`n$([IO.File]::ReadAllText($file.FullName) -replace '\r?\n', "`r`n")`r`n" }
}
# AccessKit's crates contain code from Chromium, and none of them includes its license.
$texts += "$('=' * 80)`r`nCode from Chromium in the accesskit crates`r`nhttps://github.com/AccessKit/accesskit`r`n`r`n" +
    ([IO.File]::ReadAllText("$root\installer\accesskit-LICENSE.chromium") -replace '\r?\n', "`r`n")
# Two crates contain names from specifications of the W3C, whose license is only in their source.
$texts += "$('=' * 80)`r`nNames from specifications of the W3C in the winit and cursor-icon crates`r`n`r`n" +
    ([IO.File]::ReadAllText("$root\installer\w3c-LICENSE.txt") -replace '\r?\n', "`r`n")
[IO.File]::WriteAllText("$root\target\THIRD-PARTY-LICENSES.txt", "NotepadP2 contains the software and fonts below. Where one offers a choice of licenses, NotepadP2 uses it under Apache-2.0, or else the license whose text is below.`r`n`r`n" + ($texts -join "`r`n"))

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
& $iscc /Qp "/DAppVersion=$version" installer\notepadp2.iss
if ($LASTEXITCODE) { throw 'Inno Setup could not build the installer' }
Write-Host "Wrote $root\target\installer\NotepadP2-setup-$version.exe"
