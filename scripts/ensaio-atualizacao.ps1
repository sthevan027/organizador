<#
  Ensaio da atualizacao, de ponta a ponta, com chaves de teste. SO RODA NA CI
  (maquina descartavel do GitHub, ja com administrador): instala de verdade e
  confia num certificado local. Em qualquer outro computador ele se recusa.

  Uso (pela CI, nesta ordem):
    ensaio-atualizacao.ps1 -Passo construir   (chaves, certificado, 3 instaladores)
    ensaio-atualizacao.ps1 -Passo instalar    (instala a versao N)
    (a CI liga o aviso semanal)
    ensaio-atualizacao.ps1 -Passo ensaiar     (recusas e, por fim, N para N+1)
#>
param(
  [Parameter(Mandatory)][ValidateSet('construir', 'instalar', 'ensaiar')][string]$Passo
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
  Write-Host 'Recusado: este ensaio instala de verdade e so roda na CI.'
  exit 2
}

$trabalho = Join-Path $env:RUNNER_TEMP 'ensaio-atualizacao'
$site = Join-Path $trabalho 'site'
$porta = 8443
$exe = Join-Path $env:ProgramFiles 'Varrebit\varrebit.exe'
$dados = Join-Path $env:LOCALAPPDATA 'Varrebit'
$tarefa = 'Varrebit - Aviso semanal'
# N: instalada. N+1: a atualizacao. Antiga: para as recusas.
$n = '2.0.0'
$maior = '2.0.1'
$antiga = '1.9.9'

function Instalador([string]$versao) { Join-Path $trabalho "Varrebit_${versao}_x64-setup.exe" }

function VersaoInstalada {
  $v = (Get-Item $exe).VersionInfo
  "$($v.FileMajorPart).$($v.FileMinorPart).$($v.FileBuildPart)"
}

function Construir {
  New-Item -ItemType Directory -Force $trabalho, $site | Out-Null
  foreach ($nome in 'certa', 'outra') {
    bun run tauri signer generate --ci -w (Join-Path $trabalho "$nome.key")
  }
  openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=localhost `
    -addext 'subjectAltName=DNS:localhost' -addext 'extendedKeyUsage=serverAuth' `
    -addext 'basicConstraints=critical,CA:FALSE' `
    -keyout (Join-Path $trabalho 'tls.key') -out (Join-Path $trabalho 'tls.crt')

  $publica = (Get-Content (Join-Path $trabalho 'certa.key.pub') -Raw).Trim()
  foreach ($versao in $n, $maior, $antiga) {
    $config = Join-Path $trabalho "config-$versao.json"
    @{
      version = $versao
      plugins = @{ updater = @{ pubkey = $publica; endpoints = @("https://localhost:$porta/latest.json") } }
    } | ConvertTo-Json -Depth 5 | Set-Content $config -Encoding utf8NoBOM
    $saida = 'src-tauri/target/release/bundle/nsis'
    if (Test-Path $saida) { Remove-Item $saida -Recurse -Force }
    bun run tauri build --config src-tauri/tauri.instalador.conf.json --config $config `
      --features ensaio-atualizacao --bundles nsis
    Copy-Item (Join-Path $saida "Varrebit_${versao}_x64-setup.exe") (Instalador $versao)
  }
}

function Instalar {
  $p = Start-Process (Instalador $n) -ArgumentList '/S' -PassThru -Wait
  if ($p.ExitCode -ne 0) { throw "a instalacao saiu com $($p.ExitCode)" }
  if ((VersaoInstalada) -ne $n) { throw "esperava $n instalada, veio $(VersaoInstalada)" }
}

# Assina uma copia do arquivo e devolve a assinatura.
function Assinar([string]$arquivo, [string]$chave, [string]$versao) {
  $copia = Join-Path $trabalho 'a-assinar.exe'
  Copy-Item $arquivo $copia -Force
  Remove-Item "$copia.sig" -ErrorAction SilentlyContinue
  bun run tauri signer sign -f (Join-Path $trabalho "$chave.key") --password= --app-version $versao $copia | Out-Null
  return (Get-Content "$copia.sig" -Raw).Trim()
}

function Anunciar([string]$versao, [string]$arquivo, [string]$assinatura) {
  Get-ChildItem $site | Remove-Item -Force
  Copy-Item $arquivo (Join-Path $site 'setup.exe')
  @{
    version   = $versao
    platforms = @{ 'windows-x86_64' = @{ url = "https://localhost:$porta/setup.exe"; signature = $assinatura } }
  } | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $site 'latest.json') -Encoding utf8NoBOM
}

# Roda o app instalado no modo de ensaio. Sem -Wait: o instalador e o app
# reaberto sao filhos dele.
function Rodar {
  $resposta = Join-Path $trabalho 'resposta.txt'
  Remove-Item $resposta -ErrorAction SilentlyContinue
  $p = Start-Process $exe -ArgumentList '--ensaio-atualizar', "`"$resposta`"" -PassThru
  if (-not $p.WaitForExit(180000)) {
    $p.Kill()
    throw 'o app nao terminou o ensaio em 3 minutos'
  }
  if (-not (Test-Path $resposta)) { throw "o app saiu com $($p.ExitCode) sem responder" }
  return (Get-Content $resposta -Raw).Trim()
}

function Esperar([scriptblock]$condicao, [string]$oque) {
  $fim = (Get-Date).AddMinutes(3)
  while (-not (& $condicao)) {
    if ((Get-Date) -gt $fim) { throw "passaram 3 minutos esperando: $oque" }
    Start-Sleep -Seconds 2
  }
}

function TarefaExiste {
  # O nome leva o SID da conta: uma tarefa por conta.
  $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
  return [bool](Get-ScheduledTask -TaskPath '\' -TaskName "$tarefa $sid" -ErrorAction SilentlyContinue)
}

function Ensaiar {
  if (-not (TarefaExiste)) { throw 'o aviso semanal devia estar ligado antes do ensaio' }
  $aviso = Get-Content (Join-Path $dados 'aviso.json') -Raw
  $historico = Join-Path $dados 'historico.json'
  Set-Content $historico '[]' -NoNewline

  $servidor = Join-Path $trabalho 'servidor.py'
  @'
import functools, http.server, ssl, sys
site, cert, key, porta = sys.argv[1:5]
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=site)
httpd = http.server.ThreadingHTTPServer(("localhost", int(porta)), handler)
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(cert, key)
httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
httpd.serve_forever()
'@ | Set-Content $servidor
  $confiado = Import-Certificate -FilePath (Join-Path $trabalho 'tls.crt') -CertStoreLocation Cert:\LocalMachine\Root
  $web = Start-Process python -ArgumentList '-I', "`"$servidor`"", "`"$site`"",
    "`"$(Join-Path $trabalho 'tls.crt')`"", "`"$(Join-Path $trabalho 'tls.key')`"", $porta -PassThru

  try {
    $novo = Instalador $maior
    $velho = Instalador $antiga
    $assinatura = Assinar $novo 'certa' $maior
    $alterado = Join-Path $trabalho 'alterado.exe'
    Copy-Item $novo $alterado -Force
    Add-Content $alterado -Value ([byte[]](0)) -AsByteStream

    $casos = @(
      @{ Nome = 'assinatura de outra chave'; Versao = $maior; Arquivo = $novo
         Assinatura = (Assinar $novo 'outra' $maior); Espera = 'AtualizacaoRecusada' }
      @{ Nome = 'arquivo alterado'; Versao = $maior; Arquivo = $alterado
         Assinatura = $assinatura; Espera = 'AtualizacaoRecusada' }
      @{ Nome = 'versao menor anunciada'; Versao = $antiga; Arquivo = $velho
         Assinatura = (Assinar $velho 'certa' $antiga); Espera = 'EmDia' }
      @{ Nome = 'mesma versao anunciada'; Versao = $n; Arquivo = (Instalador $n)
         Assinatura = (Assinar (Instalador $n) 'certa' $n); Espera = 'EmDia' }
      @{ Nome = 'antigo anunciado como novo (assinado como antigo)'; Versao = $maior; Arquivo = $velho
         Assinatura = (Assinar $velho 'certa' $antiga); Espera = 'AtualizacaoRecusada' }
      @{ Nome = 'antigo anunciado como novo (assinado como novo)'; Versao = $maior; Arquivo = $velho
         Assinatura = (Assinar $velho 'certa' $maior); Espera = 'AtualizacaoRecusada' }
    )
    foreach ($c in $casos) {
      Anunciar $c.Versao $c.Arquivo $c.Assinatura
      $veio = Rodar
      Write-Host "$($c.Nome): $veio"
      if ($veio -ne $c.Espera) { throw "$($c.Nome): esperava $($c.Espera), veio $veio" }
      Start-Sleep -Seconds 2
      if ((VersaoInstalada) -ne $n) { throw "$($c.Nome): a versao instalada mudou para $(VersaoInstalada)" }
    }

    Anunciar $maior $novo $assinatura
    $veio = Rodar
    Write-Host "atualizacao valida: $veio"
    if ($veio -ne 'instalando') { throw "a atualizacao valida foi recusada: $veio" }
    Esperar { -not (Get-Process "Varrebit_${maior}_x64-setup" -ErrorAction SilentlyContinue) } 'o instalador terminar'
    Esperar { (Test-Path $exe) -and (VersaoInstalada) -eq $maior } "a versao $maior"
    Write-Host "instalada: $(VersaoInstalada)"

    if (-not (TarefaExiste)) { throw 'o aviso semanal sumiu na atualizacao' }
    if ((Get-Content (Join-Path $dados 'aviso.json') -Raw) -ne $aviso) { throw 'a configuracao do aviso mudou' }
    if (-not (Test-Path $historico) -or (Get-Content $historico -Raw) -ne '[]') { throw 'o historico nao ficou como estava' }
    Write-Host 'historico, configuracao e aviso semanal continuam'
  }
  finally {
    Get-Process varrebit -ErrorAction SilentlyContinue | Stop-Process -Force
    Stop-Process -Id $web.Id -Force -ErrorAction SilentlyContinue
    Remove-Item "Cert:\LocalMachine\Root\$($confiado.Thumbprint)" -ErrorAction SilentlyContinue
  }
}

& $Passo
