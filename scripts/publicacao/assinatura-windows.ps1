<#
Assinatura do Windows (Authenticode) na publicação. Só roda na máquina descartável
do GitHub: instala certificado, confia nele para conferir e instala o app.

  importar  põe o certificado dos segredos no armazenamento do usuário
  conferir  exige assinatura íntegra, com carimbo de tempo, do certificado esperado
  remover   tira o certificado (e a chave) do armazenamento
  ensaio    cria um certificado descartável para o ensaio
#>
param(
    [Parameter(Mandatory)][ValidateSet('importar', 'conferir', 'remover', 'ensaio')][string]$Passo,
    [string[]]$Arquivos
)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'este script só roda no GitHub Actions' }

function Get-Impressao {
    if ($env:IMPRESSAO -notmatch '^[0-9A-F]{40}$') { throw 'falta a impressão digital esperada (IMPRESSAO)' }
    $env:IMPRESSAO
}

switch ($Passo) {
    'importar' {
        foreach ($segredo in 'WINDOWS_CERTIFICATE', 'WINDOWS_CERTIFICATE_PASSWORD') {
            if (-not [Environment]::GetEnvironmentVariable($segredo)) { throw "falta o segredo $segredo no ambiente release" }
        }
        $impressao = Get-Impressao
        $pfx = Join-Path $env:RUNNER_TEMP 'assinatura.pfx'
        try {
            [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE))
            $senha = ConvertTo-SecureString $env:WINDOWS_CERTIFICATE_PASSWORD -AsPlainText -Force
            $importados = @(Import-PfxCertificate -FilePath $pfx -CertStoreLocation Cert:\CurrentUser\My -Password $senha)
        } finally {
            Remove-Item $pfx -Force -ErrorAction SilentlyContinue
        }
        if (-not ($importados | Where-Object { $_.Thumbprint -eq $impressao -and $_.HasPrivateKey })) {
            $importados | ForEach-Object { Remove-Item "Cert:\CurrentUser\My\$($_.Thumbprint)" -DeleteKey }
            throw "o certificado do segredo não é o esperado (impressão digital $impressao)"
        }
        Write-Host "certificado importado: $impressao"
    }
    'conferir' {
        $impressao = Get-Impressao
        if (-not $Arquivos) { throw 'nenhum arquivo para conferir' }
        foreach ($arquivo in $Arquivos) {
            if (-not (Test-Path -LiteralPath $arquivo)) { throw "arquivo não encontrado: $arquivo" }
            $a = Get-AuthenticodeSignature -LiteralPath $arquivo
            if (-not $a.SignerCertificate) { throw "sem assinatura: $arquivo" }
            if ($a.SignerCertificate.Thumbprint -ne $impressao) {
                throw "assinante errado em ${arquivo}: $($a.SignerCertificate.Thumbprint) ($($a.SignerCertificate.Subject))"
            }
            # O certificado é próprio: o Windows só valida o arquivo se confiar nele.
            # A confiança é dada aqui, só depois de a impressão digital conferir, e só
            # nesta máquina descartável. Arquivo alterado continua inválido.
            if ($a.Status -ne 'Valid') {
                $raiz = [Security.Cryptography.X509Certificates.X509Store]::new('Root', 'LocalMachine')
                $raiz.Open('ReadWrite')
                $raiz.Add([Security.Cryptography.X509Certificates.X509Certificate2]::new($a.SignerCertificate.RawData))
                $raiz.Close()
                $a = Get-AuthenticodeSignature -LiteralPath $arquivo
            }
            if ($a.Status -ne 'Valid') { throw "assinatura inválida em ${arquivo}: $($a.Status) - $($a.StatusMessage)" }
            if (-not $a.TimeStamperCertificate) { throw "sem carimbo de tempo: $arquivo" }
            Write-Host "assinatura conferida: $arquivo"
        }
    }
    'remover' {
        $caminho = "Cert:\CurrentUser\My\$(Get-Impressao)"
        if (Test-Path $caminho) { Remove-Item $caminho -DeleteKey }
    }
    'ensaio' {
        # Mesmo formato do certificado real: uma raiz própria emite o de assinatura.
        $r = New-SelfSignedCertificate -Type Custom -Subject 'CN=Ensaio Raiz' -KeyUsage CertSign, CRLSign, DigitalSignature `
            -TextExtension '2.5.29.19={critical}{text}ca=true' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(2)
        $c = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Ensaio descartavel' -Signer $r `
            -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
        $texto = [Guid]::NewGuid().ToString('N')
        $pfx = Join-Path $env:RUNNER_TEMP 'ensaio.pfx'
        Export-PfxCertificate -Cert $c -FilePath $pfx -Password (ConvertTo-SecureString $texto -AsPlainText -Force) | Out-Null
        foreach ($x in $c, $r) { Remove-Item "Cert:\CurrentUser\My\$($x.Thumbprint)" -DeleteKey }
        Remove-Item "Cert:\CurrentUser\CA\$($r.Thumbprint)" -ErrorAction SilentlyContinue
        $base64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($pfx))
        Remove-Item $pfx -Force
        Write-Host "::add-mask::$texto"
        Write-Host "::add-mask::$base64"
        "IMPRESSAO=$($c.Thumbprint)", "ENSAIO_PFX=$base64", "ENSAIO_PFX_SENHA=$texto" >> $env:GITHUB_ENV
        "impressao=$($c.Thumbprint)" >> $env:GITHUB_OUTPUT
    }
}
