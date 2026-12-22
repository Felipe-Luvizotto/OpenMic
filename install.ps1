# Installs the OpenMic desktop app on Windows, for the current user.
#
#   irm https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.ps1 | iex
#
# Afterwards open it from the Start menu. "Check for updates" in the app, or
# running this again, fetches the latest version. To remove OpenMic, run
# `uninstall.ps1` in %LOCALAPPDATA%\Programs\OpenMic.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # drawing it makes downloads crawl
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $updates = if ($env:OPENMIC_UPDATES) { $env:OPENMIC_UPDATES } else {
        'https://github.com/Felipe-Luvizotto/OpenMic/releases/download/desktop-latest'
    }
    $app = Join-Path $env:LOCALAPPDATA 'Programs\OpenMic'
    $mark = 'installed-by-openmic'
    # Also right on ARM computers, which run these programs too.
    $archive = 'openmic-windows-x86_64.tar.gz'

    if ((Test-Path $app) -and -not (Test-Path (Join-Path $app $mark))) {
        throw "$app already exists and was not created by this installer"
    }
    $staging = Join-Path $env:LOCALAPPDATA ('Programs\.openmic-' + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force (Join-Path $staging 'app') | Out-Null
    try {
        Write-Host 'Downloading OpenMic...'
        # curl.exe and tar.exe come with Windows 10 and later.
        $list = & curl.exe --fail --silent --show-error --location "$updates/builds.txt"
        if ($LASTEXITCODE -ne 0) { throw 'the download failed; check the internet connection' }
        $line = $list | Where-Object { $_ -match "^(\w{64})  $([regex]::Escape($archive))$" } | Select-Object -First 1
        if (-not $line) { throw 'there is no version for this computer' }
        $file = Join-Path $staging $archive
        & curl.exe --fail --silent --show-error --location --output $file "$updates/$archive"
        if ($LASTEXITCODE -ne 0) { throw 'the download failed; check the internet connection' }
        if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $line.Substring(0, 64)) {
            throw 'the download was damaged; try again'
        }
        & "$env:SystemRoot\System32\tar.exe" -xzf $file -C (Join-Path $staging 'app')
        if ($LASTEXITCODE -ne 0) { throw 'could not unpack the download' }
        New-Item -ItemType File (Join-Path $staging "app\$mark") | Out-Null

        if (Test-Path $app) {
            # Fails, leaving everything as it was, if OpenMic is open.
            try { Move-Item $app (Join-Path $staging 'previous') } catch { throw 'close OpenMic and try again' }
        }
        Move-Item (Join-Path $staging 'app') $app
    } finally {
        Remove-Item -Recurse -Force $staging -ErrorAction SilentlyContinue
    }

    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'OpenMic.lnk'))
    $shortcut.TargetPath = Join-Path $app 'openmic.exe'
    $shortcut.Arguments = ''
    $shortcut.WorkingDirectory = $app
    $shortcut.IconLocation = Join-Path $app 'openmic.ico'
    $shortcut.Save()

    Write-Host ''
    Write-Host 'Done. Open OpenMic from the Start menu.'
    Write-Host 'The first time, allow it on private networks if the firewall asks.'
}
