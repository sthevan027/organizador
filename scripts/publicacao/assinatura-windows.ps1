<#
Assinatura do Windows (Authenticode) na publicação. Só roda na máquina descartável
do GitHub: instala certificado, confia nele para conferir e instala o app.

  importar  põe o certificado dos segredos no armazenamento do usuário; o .pfx só pode
            ter uma chave privada, a do assinante esperado
  conferir  exige assinatura íntegra, com carimbo de tempo, do certificado esperado,
            com a cadeia terminando na raiz esperada
  remover   tira do armazenamento tudo o que este script pôs lá
  ensaio    cria certificados descartáveis e os arquivos que devem ser recusados

A raiz é pública: vem de raiz-sthevan-dev.cer, nesta pasta, e só vale se a impressão
digital for a de IMPRESSAO_RAIZ. No ensaio, vem de RAIZ_ENSAIO (base64).
#>
param(
    [Parameter(Mandatory)][ValidateSet('importar', 'conferir', 'remover', 'ensaio')][string]$Passo,
    [string[]]$Arquivos
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'este script só roda em máquina descartável do GitHub Actions'
}

function Get-Impressao {
    if ($env:IMPRESSAO -notmatch '^[0-9A-F]{40}$') { throw 'falta a impressão digital esperada (IMPRESSAO)' }
    $env:IMPRESSAO
}

function Get-Raiz {
    if ($env:IMPRESSAO_RAIZ -notmatch '^[0-9A-F]{40}$') { throw 'falta a impressão digital da raiz esperada (IMPRESSAO_RAIZ)' }
    if ($env:RAIZ_ENSAIO) {
        $bytes = [Convert]::FromBase64String($env:RAIZ_ENSAIO)
    } else {
        $arquivo = Join-Path $PSScriptRoot 'raiz-sthevan-dev.cer'
        if (-not (Test-Path -LiteralPath $arquivo)) { throw 'falta o certificado público da raiz: scripts/publicacao/raiz-sthevan-dev.cer' }
        $bytes = [IO.File]::ReadAllBytes($arquivo)
    }
    $raiz = [Security.Cryptography.X509Certificates.X509Certificate2]::new([byte[]]$bytes)
    if ($raiz.Thumbprint -ne $env:IMPRESSAO_RAIZ) { throw "o certificado da raiz não é o esperado (impressão digital $env:IMPRESSAO_RAIZ)" }
    $raiz
}

# Limpeza: antes de pôr um certificado na máquina, anota a impressão digital e onde
# ele já existia. Remover apaga só o que apareceu depois.
$lojas = 'LocalMachine\Root', 'LocalMachine\CA', 'CurrentUser\My', 'CurrentUser\CA', 'CurrentUser\Root'
$anotacao = Join-Path $env:RUNNER_TEMP 'certificados.json'

function Get-Anotacao {
    if (Test-Path $anotacao) { Get-Content $anotacao -Raw | ConvertFrom-Json }
    else { [pscustomobject]@{ nossos = @(); antes = @() } }
}

function Get-Presentes([string[]]$impressoes) {
    foreach ($loja in $lojas) {
        foreach ($i in $impressoes) { if (Test-Path "Cert:\$loja\$i") { "Cert:\$loja\$i" } }
    }
}

function Add-Anotacao([string[]]$impressoes) {
    $a = Get-Anotacao
    $novas = @($impressoes | Where-Object { $_ -notin $a.nossos })
    if (-not $novas) { return }
    @{ nossos = @($a.nossos) + $novas; antes = @($a.antes) + @(Get-Presentes $novas) } | ConvertTo-Json | Set-Content $anotacao
}

function Remove-Anotados {
    $a = Get-Anotacao
    if (-not $a.nossos) { return }
    foreach ($caminho in @(Get-Presentes $a.nossos | Where-Object { $_ -notin $a.antes })) {
        # A visão do usuário herda a da máquina: o item pode já ter saído.
        if (-not (Test-Path $caminho)) { continue }
        if ((Get-Item $caminho).HasPrivateKey -and $caminho -like '*\My\*') { Remove-Item $caminho -DeleteKey }
        else { Remove-Item $caminho }
        Write-Host "certificado removido: $caminho"
    }
    $sobrou = @(Get-Presentes $a.nossos | Where-Object { $_ -notin $a.antes })
    if ($sobrou) { throw "certificado não removido: $($sobrou -join ', ')" }
}

switch ($Passo) {
    'importar' {
        foreach ($segredo in 'WINDOWS_CERTIFICATE', 'WINDOWS_CERTIFICATE_PASSWORD') {
            if (-not [Environment]::GetEnvironmentVariable($segredo)) { throw "falta o segredo $segredo no ambiente release" }
        }
        $impressao = Get-Impressao
        $raiz = Get-Raiz
        $bytes = [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE)
        # O .pfx pode trazer outros certificados da cadeia: todos entram na anotação.
        $conteudo = [Security.Cryptography.X509Certificates.X509Certificate2Collection]::new()
        $conteudo.Import($bytes, $env:WINDOWS_CERTIFICATE_PASSWORD, 'EphemeralKeySet')
        # Conferido antes de qualquer certificado entrar no armazenamento.
        $comChave = @($conteudo | Where-Object HasPrivateKey)
        if ($comChave.Count -ne 1) {
            throw "o .pfx tem de ter exatamente uma chave privada, a do certificado de assinatura (tem $($comChave.Count))"
        }
        if ($comChave[0].Thumbprint -ne $impressao) { throw "o certificado do segredo não é o esperado (impressão digital $impressao)" }
        Add-Anotacao (@($conteudo | ForEach-Object Thumbprint) + $raiz.Thumbprint)
        $pfx = Join-Path $env:RUNNER_TEMP 'assinatura.pfx'
        try {
            [IO.File]::WriteAllBytes($pfx, $bytes)
            $senha = ConvertTo-SecureString $env:WINDOWS_CERTIFICATE_PASSWORD -AsPlainText -Force
            Import-PfxCertificate -FilePath $pfx -CertStoreLocation Cert:\CurrentUser\My -Password $senha | Out-Null
        } finally {
            Remove-Item $pfx -Force -ErrorAction SilentlyContinue
        }
        $certificado = Get-Item "Cert:\CurrentUser\My\$impressao" -ErrorAction SilentlyContinue
        if (-not $certificado.HasPrivateKey) {
            Remove-Anotados
            throw "o certificado não foi importado com a chave privada (impressão digital $impressao)"
        }
        Write-Host "certificado importado: $impressao"
    }
    'conferir' {
        $impressao = Get-Impressao
        if (-not $Arquivos) { throw 'nenhum arquivo para conferir' }
        # O Windows só valida o arquivo se confiar na raiz. A confiança é dada só à
        # raiz fixada e só nesta máquina descartável.
        $raiz = Get-Raiz
        Add-Anotacao $raiz.Thumbprint
        $loja = [Security.Cryptography.X509Certificates.X509Store]::new('Root', 'LocalMachine')
        $loja.Open('ReadWrite')
        $loja.Add($raiz)
        $loja.Close()
        foreach ($arquivo in $Arquivos) {
            if (-not (Test-Path -LiteralPath $arquivo)) { throw "arquivo não encontrado: $arquivo" }
            $a = Get-AuthenticodeSignature -LiteralPath $arquivo
            if (-not $a.SignerCertificate) { throw "sem assinatura: $arquivo" }
            if ($a.SignerCertificate.Thumbprint -ne $impressao) {
                throw "assinante errado em ${arquivo}: $($a.SignerCertificate.Thumbprint) ($($a.SignerCertificate.Subject))"
            }
            $cadeia = [Security.Cryptography.X509Certificates.X509Chain]::new()
            $cadeia.ChainPolicy.RevocationMode = 'NoCheck'
            $null = $cadeia.Build($a.SignerCertificate)
            $topo = $cadeia.ChainElements[$cadeia.ChainElements.Count - 1].Certificate.Thumbprint
            if ($topo -ne $raiz.Thumbprint) { throw "a cadeia não termina na raiz esperada em ${arquivo}: $topo" }
            if ($a.Status -ne 'Valid') { throw "assinatura inválida em ${arquivo}: $($a.Status) - $($a.StatusMessage)" }
            if (-not $a.TimeStamperCertificate) { throw "sem carimbo de tempo: $arquivo" }
            Write-Host "assinatura conferida: $arquivo"
        }
    }
    'remover' { Remove-Anotados }
    'ensaio' {
        if (-not $Arquivos) { throw 'falta o programa sem assinatura para os casos de recusa' }
        function New-Raiz([string]$nome) {
            New-SelfSignedCertificate -Type Custom -Subject "CN=$nome" -KeyUsage CertSign, CRLSign, DigitalSignature `
                -TextExtension '2.5.29.19={critical}{text}ca=true' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(2)
        }
        function New-Assinante([string]$nome, $raiz) {
            New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=$nome" -Signer $raiz `
                -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
        }
        # Mesmo formato do certificado real: uma raiz própria emite o de assinatura.
        $raiz = New-Raiz 'Ensaio Raiz'
        $certo = New-Assinante 'Ensaio descartavel' $raiz
        $outro = New-Assinante 'Ensaio outro assinante' $raiz
        $outraRaiz = New-Raiz 'Ensaio Outra Raiz'
        $deFora = New-Assinante 'Ensaio de fora' $outraRaiz

        $pasta = New-Item -ItemType Directory -Force (Join-Path $env:RUNNER_TEMP 'recusar')
        foreach ($caso in @{ nome = 'outro-assinante.exe'; certificado = $outro }, @{ nome = 'outra-raiz.exe'; certificado = $deFora }) {
            $alvo = Join-Path $pasta $caso.nome
            Copy-Item $Arquivos[0] $alvo
            $r = Set-AuthenticodeSignature -FilePath $alvo -Certificate $caso.certificado -HashAlgorithm SHA256 -TimestampServer 'http://timestamp.digicert.com'
            if (-not $r.SignerCertificate) { throw "não foi possível assinar $($caso.nome): $($r.StatusMessage)" }
        }
        [IO.File]::WriteAllBytes((Join-Path $pasta 'outra-raiz.cer'), $outraRaiz.RawData)

        $texto = [Guid]::NewGuid().ToString('N')
        $pfx = Join-Path $env:RUNNER_TEMP 'ensaio.pfx'
        $senha = ConvertTo-SecureString $texto -AsPlainText -Force
        Export-PfxCertificate -Cert $certo -FilePath $pfx -Password $senha | Out-Null
        # Caso de recusa: o mesmo .pfx com a chave da raiz junto.
        $pfxDuas = Join-Path $env:RUNNER_TEMP 'ensaio-duas.pfx'
        $certo, $raiz | Export-PfxCertificate -FilePath $pfxDuas -Password $senha | Out-Null
        foreach ($x in $certo, $outro, $deFora, $raiz, $outraRaiz) {
            Remove-Item "Cert:\CurrentUser\My\$($x.Thumbprint)" -DeleteKey
            Remove-Item "Cert:\CurrentUser\CA\$($x.Thumbprint)" -ErrorAction SilentlyContinue
        }
        $base64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($pfx))
        $duas = [Convert]::ToBase64String([IO.File]::ReadAllBytes($pfxDuas))
        Remove-Item $pfx, $pfxDuas -Force
        Write-Host "::add-mask::$texto"
        Write-Host "::add-mask::$base64"
        Write-Host "::add-mask::$duas"
        $publica = [Convert]::ToBase64String($raiz.RawData)
        "IMPRESSAO=$($certo.Thumbprint)", "IMPRESSAO_RAIZ=$($raiz.Thumbprint)", "RAIZ_ENSAIO=$publica",
            "ENSAIO_PFX=$base64", "ENSAIO_PFX_DUAS=$duas", "ENSAIO_PFX_SENHA=$texto" >> $env:GITHUB_ENV
        "impressao=$($certo.Thumbprint)", "impressao_raiz=$($raiz.Thumbprint)", "raiz=$publica" >> $env:GITHUB_OUTPUT
    }
}
