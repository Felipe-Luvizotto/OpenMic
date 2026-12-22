# Removes an OpenMic installed by install.ps1.
$ErrorActionPreference = 'Stop'
$app = Join-Path $env:LOCALAPPDATA 'Programs\OpenMic'
# Only ever delete a folder install.ps1 made.
if (-not (Test-Path (Join-Path $app 'installed-by-openmic'))) {
    throw "$app was not created by install.ps1; remove it yourself"
}
Set-Location $env:USERPROFILE
Get-Process openmic -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$app\*" } | Stop-Process -Force -PassThru | Wait-Process
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'OpenMic.lnk'
if (Test-Path $shortcut) { Remove-Item $shortcut }
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name OpenMic -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $app
Write-Host "OpenMic removed. Settings and paired phones are still in $env:USERPROFILE\.config\openmic."
