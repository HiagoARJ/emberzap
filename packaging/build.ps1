<#
.SYNOPSIS
    Compila o emberzap em release e gera o instalador e o .zip portátil.

.DESCRIPTION
    Produz em dist\:
      emberzap-<versão>-x64-setup.exe     instalador (Inno Setup), se o ISCC existir
      emberzap-<versão>-x64-portable.zip  emberzap.exe + LICENSE.txt + README.md
      SHA256SUMS.txt                      somas dos arquivos acima

    A versão vem do Cargo.toml do pacote `emberzap-app` (src-tauri), que herda a do
    workspace. O build compila antes a interface (`pnpm --dir ui build`).

    Requisitos: Rust com o alvo x86_64-pc-windows-msvc (Build Tools do Visual
    Studio com "Desenvolvimento para desktop com C++"), Node com pnpm e, para o instalador,
    o Inno Setup 6.3+:
        winget install --id JRSoftware.InnoSetup -e

    Nada é assinado: o SmartScreen avisa na primeira execução do instalador e
    do executável.

.PARAMETER SkipBuild
    Não compila nada; usa o emberzap.exe que já estiver em target\release.

.PARAMETER Locked
    Passa --locked ao cargo (o CI de release usa): falha se o Cargo.lock
    precisar mudar.

.PARAMETER RequireInstaller
    Falha se o Inno Setup não for encontrado, em vez de gerar só o .zip.

.PARAMETER OutDir
    Pasta de saída (padrão: dist\ na raiz do repositório).

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File packaging\build.ps1
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$Locked,
    [switch]$RequireInstaller,
    [string]$OutDir
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

# $PSScriptRoot não é confiável em valores padrão de param() no PowerShell 5.1.
$repo = (Resolve-Path (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) '..')).Path
if (-not $OutDir) { $OutDir = Join-Path $repo 'dist' }

function Invoke-Native {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe terminou com código $LASTEXITCODE" }
}

function Find-Iscc {
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    )
    foreach ($path in $candidates) {
        if ($path -and (Test-Path $path)) { return $path }
    }
    return $null
}

Push-Location $repo
try {
    $hostLine = (& rustc -vV) | Where-Object { $_ -like 'host:*' }
    if ($hostLine -notmatch 'x86_64-pc-windows-msvc') {
        throw "este script gera pacotes x64 com o toolchain MSVC; o rustc daqui é '$hostLine'. Instale com: rustup default stable-x86_64-pc-windows-msvc"
    }

    $metadata = (& cargo metadata --format-version 1 --no-deps) | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata falhou' }
    $package = $metadata.packages | Where-Object { $_.name -eq 'emberzap-app' }
    if (-not $package) { throw 'pacote emberzap-app não encontrado no workspace' }
    $version = $package.version
    $exe = Join-Path $metadata.target_directory 'release\emberzap.exe'

    if (-not $SkipBuild) {
        Write-Host '==> pnpm --dir ui build'
        Invoke-Native pnpm @('--dir', 'ui', 'build')
        # `custom-protocol` embute a interface compilada no .exe (sem ele, o app abre o servidor do Vite).
        $cargoArgs = @('build', '-p', 'emberzap-app', '--release', '--features', 'tauri/custom-protocol')
        if ($Locked) { $cargoArgs += '--locked' }
        Write-Host "==> cargo $($cargoArgs -join ' ')"
        Invoke-Native cargo $cargoArgs
    }
    if (-not (Test-Path $exe)) { throw "não achei $exe; rode sem -SkipBuild" }

    New-Item -ItemType Directory -Force $OutDir | Out-Null
    $OutDir = (Resolve-Path $OutDir).Path
    $base = "emberzap-$version-x64"
    $produced = @()

    # --- .zip portátil -------------------------------------------------------
    # "Portátil" = sem instalador; os dados continuam em %LOCALAPPDATA%\emberzap.
    $stage = Join-Path $OutDir "stage\$base-portable"
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    New-Item -ItemType Directory -Force $stage | Out-Null
    Copy-Item $exe (Join-Path $stage 'emberzap.exe')
    Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $stage 'LICENSE.txt')
    Copy-Item (Join-Path $repo 'README.md') (Join-Path $stage 'README.md')

    $zip = Join-Path $OutDir "$base-portable.zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    Write-Host "==> $zip"
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
    Remove-Item -Recurse -Force (Join-Path $OutDir 'stage')
    $produced += $zip

    # --- instalador ----------------------------------------------------------
    $iscc = Find-Iscc
    if ($iscc) {
        $setup = Join-Path $OutDir "$base-setup.exe"
        Write-Host "==> $setup (Inno Setup: $iscc)"
        Invoke-Native $iscc @(
            '/Qp',
            "/DAppVersion=$version",
            "/DExePath=$exe",
            "/DOutputDir=$OutDir",
            (Join-Path $repo 'packaging\emberzap.iss')
        )
        $produced += $setup
    } else {
        $msg = "Inno Setup não encontrado; o instalador não foi gerado (só o .zip).`n" +
               "Instale com:  winget install --id JRSoftware.InnoSetup -e`n" +
               "e rode este script de novo (o ISCC.exe é procurado no PATH e nas pastas padrão do Inno Setup 6)."
        if ($RequireInstaller) { throw $msg }
        Write-Warning $msg
    }

    # --- somas ---------------------------------------------------------------
    $sums = Join-Path $OutDir 'SHA256SUMS.txt'
    $lines = foreach ($file in $produced) {
        $hash = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant()
        "$hash  $(Split-Path -Leaf $file)"
    }
    [System.IO.File]::WriteAllLines($sums, [string[]]$lines)

    Write-Host ''
    Write-Host "Pronto (emberzap $version):"
    foreach ($file in $produced + $sums) { Write-Host "  $file" }
} finally {
    Pop-Location
}
