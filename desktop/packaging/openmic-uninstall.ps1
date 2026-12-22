# Removes an OpenMic installed by install.ps1.
$ErrorActionPreference = 'Stop'
$app = Join-Path $env:LOCALAPPDATA 'OpenMic'
# Only ever delete a directory install.ps1 made.
if ((& git -C $app config --local --get openmic.managed) -ne 'true') {
    throw "$app was not created by install.ps1; remove it yourself"
}
Set-Location $env:USERPROFILE
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'OpenMic.lnk'
if (Test-Path $shortcut) { Remove-Item $shortcut }
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name OpenMic -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $app
Write-Host "OpenMic removed. Settings and paired phones are still in $env:USERPROFILE\.config\openmic."
