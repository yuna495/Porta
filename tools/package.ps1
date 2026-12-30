param([switch]$Offline)
$ErrorActionPreference = 'Stop'
$workspaceRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $workspaceRoot
try {
    $cargoArgs = @('+stable-x86_64-pc-windows-gnu','build','--release','--locked')
    if ($Offline) { $cargoArgs += '--offline' }
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $versionLine = Select-String -LiteralPath Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    $version = $versionLine.Matches[0].Groups[1].Value
    $targetRoot = $env:CARGO_TARGET_DIR
    if (-not $targetRoot) { $targetRoot = Join-Path $workspaceRoot 'target' }
    if (-not [IO.Path]::IsPathRooted($targetRoot)) { $targetRoot = Join-Path $workspaceRoot $targetRoot }
    $exe = Join-Path $targetRoot 'release\porta.exe'
    foreach ($required in @($exe,'LICENSE','THIRD_PARTY_NOTICES.md','licenses\rust\COPYRIGHT-library.html')) {
        if (-not (Test-Path -LiteralPath $required)) { throw "Missing distribution input: $required" }
    }
    $dist = Join-Path $workspaceRoot 'dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    # Unique staging directory: no recursive deletion or reuse of user data.
    $stage = Join-Path $workspaceRoot ('.verification\packages\'+[guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stage -Force | Out-Null
    foreach ($destination in @($dist,$stage)) {
        Copy-Item -LiteralPath $exe -Destination (Join-Path $destination 'porta.exe') -Force
        Copy-Item -LiteralPath LICENSE,THIRD_PARTY_NOTICES.md -Destination $destination -Force
        Copy-Item -LiteralPath licenses -Destination $destination -Recurse -Force
    }
    $zipName = "Porta-v$version-windows-x64.zip"
    $zip = Join-Path $dist $zipName
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force
    $lines = @()
    foreach ($name in @('porta.exe',$zipName)) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $dist $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        $lines += "$hash  $name"
    }
    $lines | Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.txt') -Encoding ascii
    $lines | Write-Output
} finally { Pop-Location }
