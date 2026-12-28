param([Parameter(Mandatory)][string]$work)
$ErrorActionPreference = 'Stop'
# Gives a GitHub machine, which has no graphics card, the OpenGL that NotepadP2 needs. For the tests of
# the installer only. Downloads go to the folder $work.
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This changes the OpenGL driver of Windows, so it only runs on a GitHub machine.' }
# Mesa draws with the processor. Pinned, and checked by its hash. It becomes the OpenGL driver of
# Windows, so the program folder stays exactly as setup makes it.
$mesa = '26.2.8'
Write-Host "Mesa $mesa"
& curl.exe -sfL --retry 3 "https://github.com/pal1000/mesa-dist-win/releases/download/$mesa/mesa3d-$mesa-release-msvc.7z" -o "$work\mesa.7z"
if ((Get-FileHash "$work\mesa.7z").Hash -ne 'e4d6da116961fc5ab94c0b94ec3717a2f1c6fb93571d39f7544a20bb56c13c53') { throw 'Mesa checksum mismatch' }
& 7z.exe e -y "-o$work\mesa" "$work\mesa.7z" 'x64\libgallium_wgl.dll' 'x64\dxil.dll' | Out-Null
Copy-Item "$work\mesa\libgallium_wgl.dll" "$env:SystemRoot\System32\mesadrv.dll"
Copy-Item "$work\mesa\dxil.dll" "$env:SystemRoot\System32\dxil.dll" -ErrorAction SilentlyContinue
$driver = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers\MSOGL'
$null = New-Item -Force $driver
$null = New-ItemProperty $driver -Name DLL -Value 'mesadrv.dll'
foreach ($value in @{ DriverVersion = 1; Flags = 1; Version = 2 }.GetEnumerator()) { $null = New-ItemProperty $driver -Name $value.Key -Value $value.Value -PropertyType DWord }
