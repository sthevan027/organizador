# Prova que a assinatura do Windows é recusada quando deve. Roda só no ensaio,
# na máquina descartável do GitHub, depois de o instalador assinado ser conferido.
param([Parameter(Mandatory)][string]$Instalador, [Parameter(Mandatory)][string]$SemAssinatura)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'este script só roda em máquina descartável do GitHub Actions'
}
$script = Join-Path $PSScriptRoot 'assinatura-windows.ps1'

function Assert-Recusa([string]$caso, [string]$esperado, [scriptblock]$acao) {
    try { & $acao } catch {
        if ("$_" -notlike "*$esperado*") { throw "${caso}: recusou por outro motivo: $_" }
        Write-Host "recusado como esperado ($caso): $_"
        return
    }
    throw "${caso}: devia ter sido recusado"
}

function Assert-SemCertificados([string]$quando) {
    $sobrou = @(foreach ($local in 'CurrentUser', 'LocalMachine') {
        foreach ($loja in 'My', 'CA', 'Root') {
            Get-ChildItem "Cert:\$local\$loja" | Where-Object Subject -like 'CN=Ensaio*' | ForEach-Object { "$local\${loja}: $($_.Subject)" }
        }
    })
    if ($sobrou) { throw "${quando}: ficaram certificados: $($sobrou -join '; ')" }
    Write-Host "nenhum certificado do ensaio na máquina ($quando)"
}

# O arquivo real da raiz não é usado para conferir no ensaio, mas um arquivo errado
# tem de aparecer no PR, não na publicação. Ser igual ao próprio certificado em DER
# garante que não vem chave privada nem outra coisa junto.
$arquivo = Join-Path $PSScriptRoot 'raiz-sthevan-dev.cer'
if (-not (Test-Path -LiteralPath $arquivo)) { throw "falta o certificado público da raiz: $arquivo" }
$bytes = [IO.File]::ReadAllBytes($arquivo)
$publica = [Security.Cryptography.X509Certificates.X509Certificate2]::new($bytes)
if ($publica.Thumbprint -ne $env:IMPRESSAO_RAIZ_OFICIAL) { throw "raiz-sthevan-dev.cer não é a raiz esperada: $($publica.Thumbprint)" }
if ($publica.HasPrivateKey -or [Convert]::ToBase64String($bytes) -ne [Convert]::ToBase64String($publica.RawData)) {
    throw 'raiz-sthevan-dev.cer tem de ser só o certificado público, em DER'
}
Write-Host "arquivo real da raiz conferido: $($publica.Thumbprint) ($($publica.Subject))"

# O passo "Remover o certificado" já rodou depois de assinar e conferir.
Assert-SemCertificados 'depois de assinar'

$certa = $env:IMPRESSAO
$raizCerta = $env:IMPRESSAO_RAIZ
$recusar = Join-Path $env:RUNNER_TEMP 'recusar'
& $script -Passo conferir -Arquivos $Instalador

Assert-Recusa 'arquivo sem assinatura' 'sem assinatura' { & $script -Passo conferir -Arquivos $SemAssinatura }

$alterado = Join-Path $env:RUNNER_TEMP 'alterado.exe'
$bytes = [IO.File]::ReadAllBytes((Resolve-Path $Instalador))
$bytes[$bytes.Length -shr 1] = $bytes[$bytes.Length -shr 1] -bxor 1
[IO.File]::WriteAllBytes($alterado, $bytes)
Assert-Recusa 'arquivo alterado' 'assinatura inválida' { & $script -Passo conferir -Arquivos $alterado }

# Mesma raiz, outro certificado de assinatura.
Assert-Recusa 'outro certificado da mesma raiz' 'assinante errado' {
    & $script -Passo conferir -Arquivos (Join-Path $recusar 'outro-assinante.exe')
}

# Raiz diferente, com a impressão digital do assinante aceita e a outra raiz confiada
# pelo Windows: só a raiz fixada pode recusar.
$deFora = Join-Path $recusar 'outra-raiz.exe'
$outraRaiz = Import-Certificate -FilePath (Join-Path $recusar 'outra-raiz.cer') -CertStoreLocation Cert:\LocalMachine\Root
try {
    $a = Get-AuthenticodeSignature -LiteralPath $deFora
    if ($a.Status -ne 'Valid') { throw "o caso de outra raiz devia ser válido para o Windows: $($a.Status)" }
    $env:IMPRESSAO = $a.SignerCertificate.Thumbprint
    Assert-Recusa 'assinado por raiz diferente' 'não termina na raiz esperada' { & $script -Passo conferir -Arquivos $deFora }
} finally {
    $env:IMPRESSAO = $certa
    Remove-Item "Cert:\LocalMachine\Root\$($outraRaiz.Thumbprint)"
}

try {
    $env:IMPRESSAO_RAIZ = '0' * 40
    Assert-Recusa 'raiz pública errada' 'raiz não é o esperado' { & $script -Passo conferir -Arquivos $Instalador }
    $env:IMPRESSAO_RAIZ = $raizCerta
    $env:IMPRESSAO = '0' * 40
    Assert-Recusa 'assinante errado no arquivo' 'assinante errado' { & $script -Passo conferir -Arquivos $Instalador }
    $env:WINDOWS_CERTIFICATE = $env:ENSAIO_PFX
    $env:WINDOWS_CERTIFICATE_PASSWORD = $env:ENSAIO_PFX_SENHA
    Assert-Recusa 'certificado errado no segredo' 'não é o esperado' { & $script -Passo importar }
    if (Test-Path "Cert:\CurrentUser\My\$certa") { throw 'o certificado recusado ficou instalado' }
    $env:IMPRESSAO = $certa
    # Sem a raiz que o passo conferir confiou: qualquer certificado depois daqui veio do .pfx.
    & $script -Passo remover
    Assert-SemCertificados 'antes do .pfx com chave a mais'
    $env:WINDOWS_CERTIFICATE = $env:ENSAIO_PFX_DUAS
    Assert-Recusa 'chave a mais no .pfx' 'exatamente uma chave privada' { & $script -Passo importar }
    Assert-SemCertificados 'depois de recusar o .pfx'
    $env:WINDOWS_CERTIFICATE = ''
    Assert-Recusa 'segredo ausente' 'falta o segredo WINDOWS_CERTIFICATE' { & $script -Passo importar }
    $env:WINDOWS_CERTIFICATE = $env:ENSAIO_PFX
    $env:WINDOWS_CERTIFICATE_PASSWORD = ''
    Assert-Recusa 'senha ausente' 'falta o segredo WINDOWS_CERTIFICATE_PASSWORD' { & $script -Passo importar }
} finally {
    $env:IMPRESSAO = $certa
    $env:IMPRESSAO_RAIZ = $raizCerta
    $env:WINDOWS_CERTIFICATE = ''
    $env:WINDOWS_CERTIFICATE_PASSWORD = ''
}

& $script -Passo remover
Assert-SemCertificados 'no fim do ensaio'
