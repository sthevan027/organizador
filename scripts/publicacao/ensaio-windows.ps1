# Prova que a assinatura do Windows é recusada quando deve. Roda só no ensaio,
# na máquina descartável do GitHub, depois de o instalador assinado ser conferido.
param([Parameter(Mandatory)][string]$Instalador, [Parameter(Mandatory)][string]$SemAssinatura)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'este script só roda no GitHub Actions' }
$script = Join-Path $PSScriptRoot 'assinatura-windows.ps1'

function Assert-Recusa([string]$caso, [string]$esperado, [scriptblock]$acao) {
    try { & $acao } catch {
        if ("$_" -notlike "*$esperado*") { throw "${caso}: recusou por outro motivo: $_" }
        Write-Host "recusado como esperado ($caso): $_"
        return
    }
    throw "${caso}: devia ter sido recusado"
}

$certa = $env:IMPRESSAO
& $script -Passo conferir -Arquivos $Instalador

Assert-Recusa 'arquivo sem assinatura' 'sem assinatura' { & $script -Passo conferir -Arquivos $SemAssinatura }

$alterado = Join-Path $env:RUNNER_TEMP 'alterado.exe'
$bytes = [IO.File]::ReadAllBytes((Resolve-Path $Instalador))
$bytes[$bytes.Length -shr 1] = $bytes[$bytes.Length -shr 1] -bxor 1
[IO.File]::WriteAllBytes($alterado, $bytes)
Assert-Recusa 'arquivo alterado' 'assinatura inválida' { & $script -Passo conferir -Arquivos $alterado }

try {
    $env:IMPRESSAO = '0' * 40
    Assert-Recusa 'assinante errado no arquivo' 'assinante errado' { & $script -Passo conferir -Arquivos $Instalador }
    $env:WINDOWS_CERTIFICATE = $env:ENSAIO_PFX
    $env:WINDOWS_CERTIFICATE_PASSWORD = $env:ENSAIO_PFX_SENHA
    Assert-Recusa 'certificado errado no segredo' 'não é o esperado' { & $script -Passo importar }
    if (Test-Path "Cert:\CurrentUser\My\$certa") { throw 'o certificado recusado ficou instalado' }
    $env:IMPRESSAO = $certa
    $env:WINDOWS_CERTIFICATE = ''
    Assert-Recusa 'segredo ausente' 'falta o segredo WINDOWS_CERTIFICATE' { & $script -Passo importar }
    $env:WINDOWS_CERTIFICATE = $env:ENSAIO_PFX
    $env:WINDOWS_CERTIFICATE_PASSWORD = ''
    Assert-Recusa 'senha ausente' 'falta o segredo WINDOWS_CERTIFICATE_PASSWORD' { & $script -Passo importar }
} finally {
    $env:IMPRESSAO = $certa
    $env:WINDOWS_CERTIFICATE = ''
    $env:WINDOWS_CERTIFICATE_PASSWORD = ''
}
