# Installs the OpenMic desktop app from source on Windows, for the current user.
#
#   irm https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.ps1 | iex
#
# Afterwards open it from the Start menu. "Check for updates" in the app, or
# running this again, fetches the latest version. To remove OpenMic, run
# `openmic-uninstall.ps1` in %LOCALAPPDATA%\OpenMic\desktop\packaging.
& {
    $ErrorActionPreference = 'Stop'
    $repo = if ($env:OPENMIC_REPO) { $env:OPENMIC_REPO } else { 'https://github.com/Felipe-Luvizotto/OpenMic.git' }
    $branch = if ($env:OPENMIC_BRANCH) { $env:OPENMIC_BRANCH } else { 'main' }
    $app = Join-Path $env:LOCALAPPDATA 'OpenMic'

    function Invoke-Checked([string]$program, [string[]]$arguments) {
        & $program @arguments
        if ($LASTEXITCODE -ne 0) { throw "$program failed (exit code $LASTEXITCODE)" }
    }
    function Update-Path {
        $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
            [Environment]::GetEnvironmentVariable('Path', 'User') + ';' + $env:Path
    }
    # The `python` that ships with Windows only opens the Microsoft Store, so
    # ask each candidate for its version instead of trusting that it exists.
    function Find-Python {
        foreach ($candidate in @('py -3', 'python')) {
            $name, $rest = $candidate -split ' '
            if (-not (Get-Command $name -ErrorAction SilentlyContinue)) { continue }
            try {
                $path = & $name @rest -c "import sys; print(sys.executable if sys.version_info >= (3, 10) else '')" 2>$null
            } catch { continue }
            if ($LASTEXITCODE -eq 0 -and $path) { return "$path".Trim() }
        }
    }
    function Install-Package([string]$id) {
        if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
            throw "$id is required and winget is not available to install it"
        }
        Write-Host "Installing $id..."
        Invoke-Checked winget @('install', '--exact', '--id', $id, '--source', 'winget',
            '--accept-source-agreements', '--accept-package-agreements')
        Update-Path
    }

    if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Install-Package 'Git.Git' }
    $python = Find-Python
    if (-not $python) {
        Install-Package 'Python.Python.3.13'
        $python = Find-Python
        if (-not $python) { throw 'Python was installed but not found; open a new terminal and try again' }
    }

    if (Test-Path (Join-Path $app '.git')) {
        if ((& git -C $app config --local --get openmic.managed) -ne 'true') {
            throw "$app already exists and was not created by this installer"
        }
        Write-Host 'Updating OpenMic...'
        Invoke-Checked git @('-C', $app, 'fetch', '--quiet', 'origin', $branch)
        Invoke-Checked git @('-C', $app, 'merge', '--ff-only', '--quiet', 'FETCH_HEAD')
    } elseif (Test-Path $app) {
        throw "$app already exists and was not created by this installer"
    } else {
        Write-Host 'Downloading OpenMic...'
        Invoke-Checked git @('clone', '--quiet', '--depth', '1', '--branch', $branch, $repo, $app)
        Invoke-Checked git @('-C', $app, 'config', 'openmic.managed', 'true')
    }

    Write-Host 'Installing Python packages (the first time takes a minute)...'
    $venv = Join-Path $app 'desktop\.venv'
    $venvPython = Join-Path $venv 'Scripts\python.exe'
    if (-not (Test-Path $venvPython)) { Invoke-Checked $python @('-m', 'venv', $venv) }
    Invoke-Checked $venvPython @('-m', 'pip', 'install', '--quiet', '--disable-pip-version-check',
        '-r', (Join-Path $app 'desktop\requirements.txt'))
    Invoke-Checked $venvPython @((Join-Path $app 'desktop\packaging\install_launcher.py'))

    Write-Host ''
    Write-Host 'Done. Open OpenMic from the Start menu.'
    Write-Host 'The first time, allow it on private networks if the firewall asks.'
}
