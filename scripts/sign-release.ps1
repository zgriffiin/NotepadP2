param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
# Writes SHA256SUMS.txt and its signature, SHA256SUMS.txt.minisig, beside the setup of a release. All
# three go to the release: "Update now" in NotepadP2 starts a setup only when the signature matches
# installer\release-key.pub. The secret key is the one that signs the releases of Folio, and minisign
# asks for its password. Needs minisign: winget install jedisct1.minisign
$minisign = (Get-Command minisign -ErrorAction SilentlyContinue).Source
if (-not $minisign) { throw 'minisign is not installed. Run: winget install jedisct1.minisign' }
$secretKey = if ($env:FOLIO_RELEASE_KEY) { $env:FOLIO_RELEASE_KEY } else { "$env:USERPROFILE\.minisign\folio-release.key" }
if (-not (Test-Path $secretKey)) { throw "The release key is missing: $secretKey. Restore it from your backup, or set FOLIO_RELEASE_KEY to its path." }

$file = Get-Item $Setup
$sums = "$($file.DirectoryName)\SHA256SUMS.txt"
$signature = "$sums.minisig"
[IO.File]::WriteAllText($sums, "$((Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant())  $($file.Name)`n")
Remove-Item $signature -ErrorAction SilentlyContinue
& $minisign -S -s $secretKey -m $sums -x $signature
if ($LASTEXITCODE) { throw 'minisign could not sign SHA256SUMS.txt' }
# -H refuses the old signature format, as NotepadP2 does.
& $minisign -V -H -p "$PSScriptRoot\..\installer\release-key.pub" -m $sums -x $signature
if ($LASTEXITCODE) { throw 'The signature does not match installer\release-key.pub.' }
Write-Host "Wrote $sums and $signature"
