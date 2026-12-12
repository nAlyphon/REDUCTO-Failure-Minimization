param(
    [Parameter(Mandatory = $true)]
    [string] $Compiler
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location -LiteralPath $root
try {
    $compilerPath = (Resolve-Path -LiteralPath $Compiler).Path
    cargo build --locked --release
    $version = (& 'target/release/reducto.exe' --version).Split(' ')[-1]
    & $compilerPath "/DMyAppVersion=$version" (Join-Path $PSScriptRoot 'reducto.iss')
    $installer = Join-Path $root "target\installer\REDUCTO-Setup-v$version-windows-x64.exe"
    $digest = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    "$digest  $([IO.Path]::GetFileName($installer))" | Set-Content -Encoding ascii -LiteralPath "$installer.sha256"
    Write-Output "Installer: $installer"
    Write-Output "SHA-256: $digest"
}
finally {
    Pop-Location
}
