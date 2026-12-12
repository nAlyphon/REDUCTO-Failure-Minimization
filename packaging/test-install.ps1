param(
    [Parameter(Mandatory = $true)]
    [string] $Setup,
    [switch] $CheckPath
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$setupPath = (Resolve-Path -LiteralPath $Setup).Path
$uninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{E78C6D6A-CC06-4772-9CFA-2D3B5186FD35}_is1'
$existing = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($uninstallKey)
if ($null -ne $existing) {
    $existing.Dispose()
    throw 'An existing REDUCTO installation is registered. Use an isolated test environment.'
}
$destination = Join-Path $root ('target\setup-smoke-' + [Guid]::NewGuid().ToString('N'))
function ReadUserPath {
    $environment = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment')
    if ($null -eq $environment) { return '' }
    try {
        return [string]$environment.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    } finally { $environment.Dispose() }
}
$prior = ReadUserPath
$tasks = if ($CheckPath) { '/TASKS=addpath' } else { '/TASKS=""' }
try {
    $arguments = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-', $tasks, ('/DIR="' + $destination + '"'))
    $install = Start-Process -FilePath $setupPath -ArgumentList $arguments -Wait -PassThru -WindowStyle Hidden
    if ($install.ExitCode -ne 0) { throw "Setup failed: $($install.ExitCode)" }
    $engine = Join-Path $destination 'reducto.exe'
    if (!(Test-Path -LiteralPath $engine)) { throw 'Installed CLI not found.' }
    & $engine --version
    & $engine --help | Out-Null
    $installedPath = ReadUserPath
    if ($CheckPath) {
        if ($destination -notin ($installedPath -split ';')) { throw 'PATH entry missing.' }
    } elseif ($installedPath -ne $prior) { throw 'PATH changed with integration disabled.' }
}
finally {
    $uninstall = Join-Path $destination 'unins000.exe'
    if (Test-Path -LiteralPath $uninstall) {
        $result = Start-Process -FilePath $uninstall -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -Wait -PassThru -WindowStyle Hidden
        if ($result.ExitCode -ne 0) { throw "Uninstaller failed: $($result.ExitCode)" }
    }
}
if (Test-Path -LiteralPath (Join-Path $destination 'reducto.exe')) { throw 'CLI remains after uninstall.' }
$after = ReadUserPath
if ($after -ne $prior) {
    throw "User PATH was not restored (before: $($prior.Length) characters; after: $($after.Length) characters)."
}
Write-Output 'Installer smoke test passed. CLI runs and uninstall restores PATH.'
