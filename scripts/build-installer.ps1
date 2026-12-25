# Builds the Rust app, the NSIS installer and latest.yml (for the in-app updater) into V<version>\.
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$rustDir = Join-Path $repoRoot 'rust'

if (-not $SkipBuild) {
    Push-Location $rustDir
    try { cargo build --release; if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" } } finally { Pop-Location }
}

$manifest = Get-Content (Join-Path $rustDir 'Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'Could not read the version from Cargo.toml.' }
$version = $Matches[1]
$parts = @((($version -split '[-+]')[0]).Split('.') | ForEach-Object { [int]$_ })
while ($parts.Count -lt 4) { $parts += 0 }
$viVersion = ($parts[0..3] -join '.')

$makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $makensis = @((Join-Path $env:LOCALAPPDATA 'tauri\NSIS-3.13\makensis.exe'), (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'), (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')) |
        Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}
if (-not $makensis) { throw 'makensis.exe was not found. Install NSIS 3.' }

$src = Join-Path $rustDir 'target\release'
if (-not (Test-Path (Join-Path $src 'sir-rgb-commander.exe'))) { throw 'Missing build output sir-rgb-commander.exe' }
$outDir = Join-Path $repoRoot "V$version"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$outFile = Join-Path $outDir "SiR-RGB-Commander-Setup-$version.exe"

& $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DVIVERSION=$viVersion" "/DSRCDIR=$src" "/DROOTDIR=$repoRoot" "/DOUTFILE=$outFile" (Join-Path $repoRoot 'installer\sir-rgb-commander.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis failed ($LASTEXITCODE)" }

# latest.yml in electron-builder's format: the in-app updater reads it to find, size-check and SHA-512-verify the installer.
$sha = [System.Security.Cryptography.SHA512]::Create(); $fs = [System.IO.File]::OpenRead($outFile)
try { $b64 = [Convert]::ToBase64String($sha.ComputeHash($fs)) } finally { $fs.Dispose(); $sha.Dispose() }
$name = Split-Path -Leaf $outFile
$size = (Get-Item -LiteralPath $outFile).Length
$date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'")
$yml = "version: $version`nfiles:`n  - url: $name`n    sha512: $b64`n    size: $size`npath: $name`nsha512: $b64`nreleaseDate: '$date'`n"
[System.IO.File]::WriteAllText((Join-Path $outDir 'latest.yml'), $yml, (New-Object System.Text.UTF8Encoding $false))
Write-Host "Built $outFile ($size bytes)"
Write-Host "Wrote $(Join-Path $outDir 'latest.yml')"
