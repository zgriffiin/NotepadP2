param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$OlderSetup, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
# Installs, updates and uninstalls NotepadP2 for real, for the current user and for all users, and
# checks the files, the registry, opening files, and that no note is lost. Run by the workflow
# .github/workflows/installer.yml. $OlderSetup has a lower version number, and a program that
# differs in its last byte. Logs and pictures of the wizard go to the folder $Out. The account of
# these machines always has admin rights, so a standard user is made to prove that an install for
# one user needs none.
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This changes the registry and the notes of the user, so it only runs on a GitHub machine.' }
Add-Type -Path "$PSScriptRoot\test-installer.cs"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$Out = (New-Item -ItemType Directory -Force $Out).FullName
$types = 'txt log md markdown xml xsd xsl xslt config json jsonc ionapi sql yaml yml ini cfg conf toml properties env cs java css' -split ' '
$data = "$env:APPDATA\NotepadP2"
$version = [regex]::Match($Setup, 'setup-(.+)\.exe$').Groups[1].Value
$work = Join-Path $env:RUNNER_TEMP 'installer-test'
$byHand = "$work\by hand\notepadp2.exe"  # a copy that was registered by hand
$copies = @{ HKCU = "$env:LOCALAPPDATA\Programs\NotepadP2"; HKLM = "$env:ProgramFiles\NotepadP2" }
$startMenus = @{ HKCU = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"; HKLM = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" }
$roots = @{ HKCU = 'HKEY_CURRENT_USER'; HKLM = 'HKEY_LOCAL_MACHINE' }
New-Item -ItemType Directory -Force $work, "$work\by hand" | Out-Null

$script:failed = 0
function Check([string]$what, $ok) {
    if ($ok) { Write-Host "ok      $what" } else { Write-Host "FAILED  $what"; $script:failed++; Save-Picture "failed-$script:failed" }
}
function Wait-For([string]$what, [scriptblock]$done, [int]$seconds = 30) {
    $until = (Get-Date).AddSeconds($seconds)
    while (-not (& $done)) {
        if ((Get-Date) -gt $until) { Check $what $false; return }
        Start-Sleep -Milliseconds 100
    }
    Check $what $true
}
function Save-Picture([string]$name) {
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    $graphics = [System.Drawing.Graphics]::FromImage($picture)
    try { $graphics.CopyFromScreen(0, 0, 0, 0, $picture.Size); $picture.Save("$Out\$name.png") }
    catch { Write-Host "No picture of $name`: $_" }
    finally { $graphics.Dispose(); $picture.Dispose() }
}
function Get-Value([string]$key, [string]$name = '') { [Microsoft.Win32.Registry]::GetValue($key, $name, $null) }

# --- The app -------------------------------------------------------------------------------------

function Get-App { Get-Process notepadp2 -ErrorAction SilentlyContinue }
function Test-Title([string]$start) { @(Get-App | Where-Object MainWindowTitle -Like "$start*NotepadP2").Count -eq 1 }
function Test-Kept([string]$text) { [bool](Get-ChildItem "$data\session*\*.txt" -ErrorAction SilentlyContinue | Select-String -SimpleMatch $text) }
function Send-Text([string]$keys) {
    [Win]::ClickTitleBar((Get-App | Select-Object -First 1).MainWindowHandle)
    Start-Sleep -Milliseconds 700
    [System.Windows.Forms.SendKeys]::SendWait($keys)
}
function Test-Running([string]$when, [string]$exe) {
    Wait-For "$when, the window is open, from $exe" {
        $open = @(Get-App); $open.Count -eq 1 -and $open[0].Path -eq $exe -and $open[0].MainWindowTitle -like '*NotepadP2'
    }
    if ($script:failed) { throw 'Stopped, because the rest needs the window' }
}

# --- The registry --------------------------------------------------------------------------------

function Register-ByHand {
    foreach ($type in $types) {
        $null = New-Item -Force "HKCU:\Software\Classes\NotepadP2.$type\DefaultIcon" -Value "$byHand,0"
        $null = New-Item -Force "HKCU:\Software\Classes\NotepadP2.$type\shell\open\command" -Value "`"$byHand`" `"%1`""
        [Microsoft.Win32.Registry]::SetValue("HKEY_CURRENT_USER\Software\Classes\.$type\OpenWithProgids", "NotepadP2.$type", '')
        [Microsoft.Win32.Registry]::SetValue('HKEY_CURRENT_USER\Software\Classes\Applications\notepadp2.exe\SupportedTypes', ".$type", '')
        [Microsoft.Win32.Registry]::SetValue('HKEY_CURRENT_USER\Software\NotepadP2\Capabilities\FileAssociations', ".$type", "NotepadP2.$type")
    }
    $null = New-Item -Force 'HKCU:\Software\Classes\Applications\notepadp2.exe\shell\open\command' -Value "`"$byHand`" `"%1`""
    [Microsoft.Win32.Registry]::SetValue('HKEY_CURRENT_USER\Software\RegisteredApplications', 'NotepadP2', 'Software\NotepadP2\Capabilities')
}
# The entries of NotepadP2 in HKCU or HKLM, one text for each.
function Get-Entries([string]$hive) {
    $software = "$($roots[$hive])\Software"
    foreach ($type in $types) {
        if (Test-Path "$hive`:\Software\Classes\NotepadP2.$type") { "NotepadP2.$type" }
        if ($null -ne (Get-Value "$software\Classes\.$type\OpenWithProgids" "NotepadP2.$type")) { "Open with .$type" }
    }
    if (Test-Path "$hive`:\Software\Classes\Applications\notepadp2.exe") { 'Applications' }
    if (Test-Path "$hive`:\Software\NotepadP2") { 'Software\NotepadP2' }
    if ($null -ne (Get-Value "$software\RegisteredApplications" 'NotepadP2')) { 'RegisteredApplications' }
}
function Test-Registered([string]$when, [string]$hive, [string]$exe) {
    $software = "$($roots[$hive])\Software"
    $open = "`"$exe`" `"%1`""
    $wrong = foreach ($type in $types) {
        if (-not (Get-Value "$software\Classes\NotepadP2.$type")) { ".$type has no name" }
        if ((Get-Value "$software\Classes\NotepadP2.$type\DefaultIcon") -ne "$exe,0") { ".$type icon" }
        if ((Get-Value "$software\Classes\NotepadP2.$type\shell\open\command") -ne $open) { ".$type command" }
        if ($null -eq (Get-Value "$software\Classes\.$type\OpenWithProgids" "NotepadP2.$type")) { ".$type Open with" }
        if ($null -eq (Get-Value "$software\Classes\Applications\notepadp2.exe\SupportedTypes" ".$type")) { ".$type supported" }
        if ((Get-Value "$software\NotepadP2\Capabilities\FileAssociations" ".$type") -ne "NotepadP2.$type") { ".$type in Settings" }
        # What Windows uses in the end, from the entries of the user and of all users.
        if ((Get-Value "HKEY_CLASSES_ROOT\NotepadP2.$type\shell\open\command") -ne $open) { ".$type opens another copy" }
        if ([Shell]::OpenWith(".$type") -notcontains $exe) { ".$type is not in Explorer's Open with list" }
    }
    if ((Get-Value 'HKEY_CLASSES_ROOT\Applications\notepadp2.exe\shell\open\command') -ne $open) { $wrong = @($wrong) + 'the app opens another copy' }
    if ((Get-Value "$software\RegisteredApplications" 'NotepadP2') -ne 'Software\NotepadP2\Capabilities') { $wrong = @($wrong) + 'not in Default apps' }
    Check "$when, all $($types.Count) file types belong to $exe $($wrong -join '; ')" (-not $wrong)
}
# The program that each file type opens in by default, as it is set by Windows or by the user.
function Get-Defaults {
    foreach ($type in $types) {
        $choice = Get-Value "HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.$type\UserChoice" 'ProgId'
        "$type=$(Get-Value "HKEY_CLASSES_ROOT\.$type")/$choice"
    }
}

# --- Setup ---------------------------------------------------------------------------------------

function Start-Program([string]$name, [string]$exe, [string]$arguments) {
    $run = Start-Process $exe -ArgumentList "$arguments /LOG=`"$Out\$name.log`"" -PassThru
    $null = $run.Handle  # without it, ExitCode stays empty
    $run
}
function Test-Result([string]$name, $run) {
    Check "$name has no problem (code $($run.ExitCode))" ($run.ExitCode -eq 0)
    if ($script:failed) { throw "Stopped after $name" }
}
# Code 7: setup stopped before it changed anything.
function Test-Refused($run) { Check "it reports that (code $($run.ExitCode)), and the installed version stays" ($run.ExitCode -eq 7 -and (Get-Uninstall 'HKCU').DisplayVersion -eq '0.0.1') }
function Invoke-Setup([string]$name, [string]$exe, [string]$arguments) {
    $run = Start-Program $name $exe $arguments
    Wait-For "$name ends" { $run.HasExited } 180
    Test-Result $name $run
}
function Get-Uninstall([string]$hive) { Get-ItemProperty "$hive`:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object DisplayName -EQ 'NotepadP2' }
# Clicks the buttons in the windows whose title starts with one of $titles, until $done. Gives back their text.
function Invoke-Windows([string]$name, [string[]]$titles, [string[]]$buttons, [scriptblock]$done) {
    $seen = @(); $until = (Get-Date).AddSeconds(120)
    while (-not (& $done)) {
        if ((Get-Date) -gt $until) { Check "$name ends" $false; break }
        foreach ($window in $titles | ForEach-Object { [Win]::Find($_) }) {
            $text = [Win]::Texts($window) -join "`n"
            if ($text -match 'Completing the') { Check "$name, NotepadP2 does not cover the last page" (-not (Get-App)) }
            if ($text -and $seen -notcontains $text) { $seen += $text; Start-Sleep -Milliseconds 700; Save-Picture "$name-$($seen.Count)" }
            foreach ($button in $buttons) { if ([Win]::Click($window, $button)) { break } }
        }
        Start-Sleep -Milliseconds 500
    }
    $seen
}
function Invoke-Wizard([string]$name, [string]$exe, [string]$arguments, [string[]]$buttons) {
    $run = Start-Program $name $exe $arguments
    $null = Invoke-Windows $name @('Setup', 'Select Setup Install Mode') $buttons { $run.HasExited }
    Test-Result $name $run
}
function Open-EveryType([string]$name, [string]$exe) {
    foreach ($type in $types) {
        Set-Content "$work\$name.$type" "a file of the type $type"
        [Shell]::Open("$work\$name.$type", "NotepadP2.$type")
        $until = (Get-Date).AddSeconds(20)
        while (-not (Test-Title "$name.$type")) {
            if ((Get-Date) -gt $until) { Check "a .$type file opens in the window" $false; break }
            Start-Sleep -Milliseconds 50
        }
    }
    Test-Running 'after opening a file of every type, one at a time' $exe
}
function Test-Uninstalled([string]$when, [string]$hive) {
    Wait-For "$when, the program folder is gone" { -not (Test-Path $copies[$hive]) }
    Check "$when, no entries are left: $(Get-Entries $hive)" (-not (Get-Entries $hive))
    Check "$when, it is not in the list of installed apps" (-not (Get-Uninstall $hive))
    Check "$when, the Start menu entry is gone" (-not (Test-Path "$($startMenus[$hive])\NotepadP2.lnk"))
    Check "$when, it is closed" (-not (Get-App))
    $keys = $types | Where-Object { Test-Path "$hive`:\Software\Classes\.$_" }
    $new = $keys | Where-Object { $keysBefore[$hive] -notcontains $_ }
    Check "$when, no empty entry is left: $new" (-not $new)
}

# --- OpenGL --------------------------------------------------------------------------------------

# These machines have no graphics card, and NotepadP2 needs OpenGL to show its window. Without it, a
# message says so.
$appData = $env:APPDATA
$env:APPDATA = "$work\no-opengl"
$app = Start-Process "$PSScriptRoot\..\target\x86_64-pc-windows-msvc\release\notepadp2.exe" -PassThru
$env:APPDATA = $appData
Wait-For 'without OpenGL, a message says why NotepadP2 closed' { $app.Refresh(); $app.MainWindowTitle -eq "NotepadP2 can't show its window" }
Save-Picture 'no-opengl'
if (-not $app.HasExited) { Stop-Process -Id $app.Id; $app.WaitForExit() }

& "$PSScriptRoot\install-opengl.ps1" $work

$policy = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
Write-Host "UAC: EnableLUA=$($policy.EnableLUA), ConsentPromptBehaviorAdmin=$($policy.ConsentPromptBehaviorAdmin)"
$defaults = Get-Defaults
$keysBefore = @{}
foreach ($hive in 'HKCU', 'HKLM') { $keysBefore[$hive] = @($types | Where-Object { Test-Path "$hive`:\Software\Classes\.$_" }) }

# --- For the current user, over a copy that was registered by hand and is open --------------------

Write-Host "`n== For the current user"
# NotepadP2 also holds the folder of a second window that ended, but writes only in the first.
$null = New-Item -ItemType Directory -Force "$data\session", "$data\session-2"
Set-Content "$data\session\1-1.txt" 'A note from last year'
Invoke-Setup 'user-1-unpack' $OlderSetup '/CURRENTUSER /VERYSILENT'  # only to get the program
Copy-Item "$($copies.HKCU)\notepadp2.exe" $byHand
Invoke-Setup 'user-2-remove' "$($copies.HKCU)\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES'
Test-Uninstalled 'after uninstalling a NotepadP2 that never ran' 'HKCU'
Register-ByHand
Start-Process $byHand
Test-Running 'before setup' $byHand
Send-Text '^n'
Send-Text 'Typed before setup{ENTER}'
Wait-For 'typing works' { Test-Title 'Typed before setup' }
Send-Text 'the last words before setup'
Invoke-Setup 'user-3-install' $OlderSetup '/CURRENTUSER /SILENT'
Test-Running 'after setup closed the copy registered by hand' "$($copies.HKCU)\notepadp2.exe"
Wait-For 'the note is in view again' { Test-Title 'Typed before setup' }
Check 'the last words are kept' (Test-Kept 'the last words before setup')
Check 'the note from last year is kept' (Test-Kept 'A note from last year')
Check 'NotepadP2 found both folders for notes' (Test-Path "$data\session-2\lock")
Test-Registered 'after setup' 'HKCU' "$($copies.HKCU)\notepadp2.exe"
Check 'nothing is installed for all users' (-not (Get-Entries 'HKLM') -and -not (Test-Path $copies.HKLM))
Check 'the Start menu has NotepadP2' (Test-Path "$($startMenus.HKCU)\NotepadP2.lnk")
Check 'there is no desktop shortcut, because nobody asked for one' (-not (Test-Path "$([Environment]::GetFolderPath('Desktop'))\NotepadP2.lnk"))
Check 'no default changed' (-not (Compare-Object $defaults @(Get-Defaults)))
Open-EveryType 'user' "$($copies.HKCU)\notepadp2.exe"

# When the notes cannot be written, closing NotepadP2 could lose text: setup leaves it open.
$app = Get-App
$denied = @{ 'new files' = $data, '(WD,AD)'; 'new notes' = "$data\session", '(WD,AD)'; 'deleting notes' = "$data\session", '(OI)(DE,DC)'; 'all access to notes' = "$data\session", '(OI)(GR,GW)' }
foreach ($what in $denied.Keys) {
    $folder, $rights = $denied[$what]
    $null = icacls $folder /deny "$(whoami):$rights"
    # "Update now" also says that the text is kept. Setup believes that only about notes it cannot see.
    $says = if ($what -eq 'all access to notes') { @('') } else { '', ' /TEXTISKEPT' }
    foreach ($keeps in $says) {
        $run = Start-Program "user-4-denied-$what$($keeps -replace ' /', '-')" $Setup "/SILENT /SUPPRESSMSGBOXES$keeps"
        Wait-For "setup$keeps gives up when Windows denies $what" { $run.HasExited } 60
        Test-Refused $run
        Check 'NotepadP2 was not closed' (-not $app.HasExited)
    }
    $null = icacls $folder /remove:d "$(whoami)"
    # Only where deleting is denied, setup cannot take its own test file, is-*.tmp, away.
    $left = @(Get-ChildItem $data -Recurse -Filter is-*.tmp)
    Check "setup left $($left.Count) files" ($left.Count -eq $(if ($what -eq 'deleting notes') { $says.Count } else { 0 }))
    $left | Remove-Item
}

# A NotepadP2 that does not answer: setup changes nothing and says so.
[Win]::Suspend($app.Handle)
$run = Start-Program 'user-4-stuck' $Setup '/SILENT /SUPPRESSMSGBOXES'
Wait-For 'setup gives up on a NotepadP2 that does not answer' { $run.HasExited } 60
Test-Refused $run
[Win]::Resume($app.Handle)
Wait-For 'NotepadP2 closes once it answers again' { -not (Get-App) }

# A NotepadP2 that could not use its folder when it started keeps nothing, though setup can write there.
Set-ItemProperty "$data\session\lock" IsReadOnly $true
Start-Process "$($copies.HKCU)\notepadp2.exe"
Test-Running 'without a place for the notes' "$($copies.HKCU)\notepadp2.exe"
$app = Get-App
$run = Start-Program 'user-4-keeps-nothing' $Setup '/SILENT /SUPPRESSMSGBOXES'
Wait-For 'setup gives up on a NotepadP2 that keeps nothing' { $run.HasExited } 60
Test-Refused $run
Check 'NotepadP2 was not closed' (-not $app.HasExited)
$null = $app.CloseMainWindow()
Wait-For 'the user can close it' { $app.HasExited }
Set-ItemProperty "$data\session\lock" IsReadOnly $false

Start-Process "$($copies.HKCU)\notepadp2.exe"
Test-Running 'after starting it again' "$($copies.HKCU)\notepadp2.exe"

Send-Text '^n'
Send-Text 'Typed before the update'
Wait-For 'typing works again' { Test-Title 'Typed before the update' }
Send-Text '^o'
Wait-For 'the window for choosing a file is open' { [Win]::Find('Open') }
$old = (Get-FileHash "$($copies.HKCU)\notepadp2.exe").Hash
$app = Get-App
Invoke-Setup 'user-4-update' $Setup '/SILENT'
Check 'the update closed the old NotepadP2 and replaced its program' ($app.HasExited -and (Get-FileHash "$($copies.HKCU)\notepadp2.exe").Hash -ne $old)
Test-Running 'after the update' "$($copies.HKCU)\notepadp2.exe"
Wait-For 'the text typed before the update is in view again' { Test-Title 'Typed before the update' }
Check "the list of installed apps has the new version, $((Get-Uninstall 'HKCU').DisplayVersion)" ((Get-Uninstall 'HKCU').DisplayVersion -eq $version -and @(Get-Uninstall 'HKCU').Count -eq 1)
Test-Registered 'after the update' 'HKCU' "$($copies.HKCU)\notepadp2.exe"

# When somebody else types the password of an admin, setup runs as that account, and finds no open notes in
# its own folder. A NotepadP2 with another folder looks the same to setup. "Update now" says that
# the text is kept.
$null = (Get-App).CloseMainWindow()
Wait-For 'NotepadP2 is closed' { -not (Get-App) }
$env:APPDATA = "$work\another account"
Start-Process "$($copies.HKCU)\notepadp2.exe"
$env:APPDATA = $appData
Test-Running 'with the notes of another account' "$($copies.HKCU)\notepadp2.exe"
Send-Text 'Typed in another account'
Wait-For 'typing works there' { Test-Title 'Typed in another account' }
$app = Get-App
$run = Start-Program 'user-4-another-refused' $Setup '/SILENT /SUPPRESSMSGBOXES'
Wait-For 'setup gives up when it does not find the notes' { $run.HasExited } 60
Check "NotepadP2 was not closed (code $($run.ExitCode))" ($run.ExitCode -eq 7 -and -not $app.HasExited)
Invoke-Setup 'user-4-another' $Setup '/SILENT /TEXTISKEPT'
Check 'after "Update now", setup closes it' $app.HasExited
Check 'the text is kept there' (Get-ChildItem "$work\another account\NotepadP2\session*\*.txt" | Select-String -SimpleMatch 'Typed in another account')
Test-Running 'after that update' "$($copies.HKCU)\notepadp2.exe"

Send-Text '^n'
Send-Text 'Typed before uninstalling'
Invoke-Setup 'user-5-uninstall' "$($copies.HKCU)\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES'
Test-Uninstalled 'after uninstalling' 'HKCU'
foreach ($text in 'A note from last year', 'the last words before setup', 'Typed before the update', 'Typed before uninstalling') { Check "the note '$text' is still there" (Test-Kept $text) }

# --- For all users, over the same entries of the user ---------------------------------------------

Write-Host "`n== For all users"
Register-ByHand
Start-Process $byHand
Test-Running 'before setup' $byHand
Wait-For 'the notes come back after installing again' { Test-Title 'Typed before uninstalling' }
Invoke-Wizard 'all-1-install' $OlderSetup '/TASKS=desktopicon' @('Install for all users (recommended)', 'Next', 'Install', 'Finish')
Wait-For 'the last page opened Windows Settings' { Get-Process SystemSettings -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 5
Save-Picture 'settings'
Get-Process SystemSettings -ErrorAction SilentlyContinue | Stop-Process -Force
Test-Running 'after setup' "$($copies.HKLM)\notepadp2.exe"
Check "the user's own entries are gone: $(Get-Entries 'HKCU')" (-not (Get-Entries 'HKCU'))
Test-Registered 'after setup' 'HKLM' "$($copies.HKLM)\notepadp2.exe"
Check 'the Start menu has NotepadP2' (Test-Path "$($startMenus.HKLM)\NotepadP2.lnk")
Check 'the desktop has NotepadP2' (Test-Path "$([Environment]::GetFolderPath('CommonDesktopDirectory'))\NotepadP2.lnk")
Check 'no default changed' (-not (Compare-Object $defaults @(Get-Defaults)))
Open-EveryType 'all' "$($copies.HKLM)\notepadp2.exe"

# The update through the wizard, as a person does it. It does not ask again for whom.
Send-Text '^n'
Send-Text 'Typed before the wizard'
Invoke-Wizard 'all-2-update' $Setup '' @('Next', 'Install', 'Finish')
Test-Running 'after the wizard' "$($copies.HKLM)\notepadp2.exe"
Check 'an update does not open Windows Settings by itself' (-not (Get-Process SystemSettings -ErrorAction SilentlyContinue))
Wait-For 'the text typed before the wizard is in view again' { Test-Title 'Typed before the wizard' }
Check "the list of installed apps has the new version, $((Get-Uninstall 'HKLM').DisplayVersion)" ((Get-Uninstall 'HKLM').DisplayVersion -eq $version)

# Uninstalling as a person does it: the messages say where the notes are.
Start-Process "$($copies.HKLM)\unins000.exe"
Wait-For 'uninstalling asks first' { [Win]::Find('NotepadP2 Uninstall') }
Check 'NotepadP2 stays open until the answer' (Get-App)
$messages = @(Invoke-Windows 'uninstall' 'NotepadP2 Uninstall' @('Yes', 'OK') { ($seen -match 'is uninstalled') -and -not [Win]::Find('NotepadP2 Uninstall') })
$messages | ForEach-Object { Write-Host "  | $($_ -replace "`n", ' / ')" }
Check 'the question and the last message say where the notes are' (@($messages -like '*%APPDATA%\NotepadP2*').Count -ge 2)
Test-Uninstalled 'after uninstalling' 'HKLM'
Check 'the desktop shortcut is gone' (-not (Test-Path "$([Environment]::GetFolderPath('CommonDesktopDirectory'))\NotepadP2.lnk"))
foreach ($text in 'A note from last year', 'the last words before setup', 'Typed before the wizard') { Check "the note '$text' is still there" (Test-Kept $text) }

# --- For a standard user -------------------------------------------------------------------------

Write-Host "`n== For a user without admin rights"
$password = ConvertTo-SecureString "Np2!$([guid]::NewGuid())" -AsPlainText -Force
$null = New-LocalUser standard -Password $password
Add-LocalGroupMember Users standard
$shared = "$env:PUBLIC\NotepadP2-setup.exe"  # the work folder belongs to the admin
Copy-Item $Setup $shared
$as = @{ Credential = New-Object pscredential "$env:COMPUTERNAME\standard", $password; LoadUserProfile = $true; WorkingDirectory = $env:PUBLIC }
$run = Start-Process $shared '/CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES' -PassThru @as
$null = $run.Handle
Wait-For 'setup ends' { $run.HasExited } 120
$program = "$env:SystemDrive\Users\standard\AppData\Local\Programs\NotepadP2"
Check "setup has no problem (code $($run.ExitCode)), and the program is in the user's own folder" ($run.ExitCode -eq 0 -and (Test-Path "$program\notepadp2.exe"))
Check 'nothing is installed for all users' (-not (Get-Entries 'HKLM') -and -not (Test-Path $copies.HKLM))
$null = Start-Process "$program\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES' @as
Wait-For 'that user can uninstall it' { -not (Test-Path $program) }

if ($script:failed) { throw "$script:failed checks failed" }
Write-Host "`nAll checks passed"
