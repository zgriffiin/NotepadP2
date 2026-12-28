param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
# Installs $Setup, which has a lower version number than any release, and updates it with "Update now"
# to the latest release on GitHub. This proves that the release is signed and complete, so run it
# after each release: gh workflow run installer.yml -f update=true
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This installs NotepadP2 and writes notes, so it only runs on a GitHub machine.' }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$work = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\update-test").FullName
$data = "$env:APPDATA\NotepadP2"
$exe = "$env:LOCALAPPDATA\Programs\NotepadP2\notepadp2.exe"
$latest = (Invoke-RestMethod 'https://api.github.com/repos/zgriffiin/NotepadP2/releases/latest').tag_name.TrimStart('v')

function Save-Picture([string]$name) {
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$Out\$name.png")
}
function Wait-For([string]$what, [scriptblock]$done, [int]$seconds = 60) {
    $until = (Get-Date).AddSeconds($seconds)
    while (-not (& $done)) {
        if ((Get-Date) -gt $until) { Save-Picture 'failed'; throw "FAILED  $what" }
        Start-Sleep -Milliseconds 300
    }
    Write-Host "ok      $what"
}
function Get-Version { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' | Where-Object DisplayName -EQ 'NotepadP2').DisplayVersion }
# What the window has with this name, as a screen reader finds it.
function Find-Named([string]$name) {
    $window = (Get-Process notepadp2 -ErrorAction SilentlyContinue | Select-Object -First 1).MainWindowHandle
    if (-not $window -or $window -eq [IntPtr]::Zero) { return }
    $named = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::NameProperty), $name
    [System.Windows.Automation.AutomationElement]::FromHandle($window).FindFirst('Descendants', $named)
}

& "$PSScriptRoot\install-opengl.ps1" $work
$run = Start-Process $Setup "/CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES /LOG=`"$Out\update-1-install.log`"" -PassThru -Wait
if ($run.ExitCode) { throw "Setup ended with code $($run.ExitCode)" }
$old = Get-Version
if (-not $old -or $old -eq $latest) { throw "The installed version is '$old'" }

# The user turned the check on, and has a note that is in no file.
$null = New-Item -ItemType Directory -Force "$data\session"
Set-Content "$data\settings.json" '{"update_check":true}'
Set-Content "$data\session\1-1.txt" 'A note from before the update'
Start-Process $exe
Wait-For "NotepadP2 $old offers version $latest" { Find-Named 'Update now' }
Save-Picture 'update-offer'
$app = Get-Process notepadp2
(Find-Named 'Update now').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
Wait-For 'the installer of the release closes the old NotepadP2' { $app.HasExited } 300
Wait-For "version $latest is installed" { (Get-Version) -eq $latest } 120
Wait-For 'NotepadP2 is open again' { $new = @(Get-Process notepadp2 -ErrorAction SilentlyContinue); $new.Count -eq 1 -and $new[0].Path -eq $exe -and $new[0].MainWindowTitle -like '*NotepadP2' }
Wait-For 'the note is still there' { Get-ChildItem "$data\session*\*.txt" | Select-String -SimpleMatch 'A note from before the update' }
Start-Sleep -Seconds 5
Save-Picture 'update-done'
if (Find-Named 'Update now') { throw 'The new version offers an update again' }
Write-Host "`nUpdated from $old to $latest"
