$ErrorActionPreference = 'Stop'
# Dependency check, run by check.ps1: known vulnerabilities in Rust crates, and crates from
# outside crates.io (deny.toml).
$root = Split-Path $PSScriptRoot -Parent

# Pinned cargo-deny release (MIT / Apache-2.0), checked by its hash, so local runs and CI match.
$denyVersion = '0.22.3'
$denySha256 = '244ce1116e926a0c16dec32fffcaac92f6580c14768c8609c3be6861291d724c'
$denyDir = Join-Path $root 'deps\cargo-deny'
$deny = Join-Path $denyDir 'cargo-deny.exe'
$denyMarker = Join-Path $denyDir '.verified'
$denyVerified = "$denyVersion $denySha256"

if (-not ((Test-Path $denyMarker) -and "$(Get-Content $denyMarker -Raw)".Trim() -eq $denyVerified -and (Test-Path $deny))) {
    if (Test-Path $denyDir) { Remove-Item $denyDir -Recurse -Force }
    $name = "cargo-deny-$denyVersion-x86_64-pc-windows-msvc"
    $staging = Join-Path $root 'deps\cargo-deny-download'
    Remove-Item $staging -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory $staging | Out-Null
    try {
        & curl.exe -fL --retry 3 "https://github.com/EmbarkStudios/cargo-deny/releases/download/$denyVersion/$name.tar.gz" -o "$staging\deny.tar.gz"
        if ($LASTEXITCODE -ne 0) { throw 'cargo-deny download failed' }
        if ((Get-FileHash "$staging\deny.tar.gz" -Algorithm SHA256).Hash.ToLowerInvariant() -ne $denySha256) { throw 'cargo-deny checksum mismatch' }
        # Windows' own tar; a Git tar on PATH misreads drive letters.
        & "$env:SystemRoot\System32\tar.exe" -xzf "$staging\deny.tar.gz" -C $staging "$name/cargo-deny.exe" "$name/LICENSE-MIT"
        if ($LASTEXITCODE -ne 0) { throw 'cargo-deny extraction failed' }
        Move-Item "$staging\$name" $denyDir
        Set-Content $denyMarker $denyVerified
    } finally {
        Remove-Item $staging -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Push-Location $root
try {
    & $deny --locked check advisories sources
    if ($LASTEXITCODE -ne 0) { throw 'cargo deny failed: a dependency has a known problem (details above)' }
} finally {
    Pop-Location
}
