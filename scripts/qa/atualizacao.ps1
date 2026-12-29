# Casos extras da atualizacao pelo app, alem do ensaio do proprio ramo. So roda na CI.
# O app roda como a pessoa roda: sem elevacao, na area de trabalho de um usuario.
param([Parameter(Mandatory)][string]$Fonte)
$Caso = 'atualizacao-app'
. (Join-Path $PSScriptRoot 'comum.ps1')

$trabalho = Join-Path $env:RUNNER_TEMP 'ensaio-atualizacao'
$site = Join-Path $trabalho 'site'
$atual = '2.0.0'; $maior = '2.0.1'
function Instalador2([string]$v) { Join-Path $trabalho "Varrebit_${v}_x64-setup.exe" }
function Assinar([string]$arquivo, [string]$chave, [string]$v) {
  $copia = Join-Path $trabalho 'a-assinar.exe'
  Copy-Item $arquivo $copia -Force; Remove-Item "$copia.sig" -ErrorAction SilentlyContinue
  Push-Location $Fonte
  try { bun run tauri signer sign -f (Join-Path $trabalho "$chave.key") --password= --app-version $v $copia | Out-Null } finally { Pop-Location }
  (Get-Content "$copia.sig" -Raw).Trim()
}
function Anunciar([string]$arquivo, [string]$assinatura, [string]$modo = 'ok') {
  Copy-Item $arquivo (Join-Path $site 'setup.exe') -Force
  @{ version = $maior; platforms = @{ 'windows-x86_64' = @{ url = 'https://localhost:8443/setup.exe'; signature = $assinatura } } } |
    ConvertTo-Json -Depth 5 | Set-Content (Join-Path $site 'latest.json') -Encoding utf8NoBOM
  Set-Content (Join-Path $trabalho 'modo.txt') $modo -NoNewline
}
function VersaoInstalada { if (Test-Path $N.Exe) { (Get-Item $N.Exe).VersionInfo.ProductVersion } else { 'sem app' } }

# Roda o app instalado no modo de ensaio e devolve o que ele respondeu.
function Atualizar([string]$quem, [int]$seg = 180) {
  $cod = "Remove-Item '$Raiz\resposta.txt' -ErrorAction SilentlyContinue
`$p = Start-Process `$N.Exe -ArgumentList '--ensaio-atualizar','$Raiz\resposta.txt' -PassThru
`$t = Get-Date
if (-not `$p.WaitForExit($($seg * 1000))) { 'NAO TERMINOU'; Stop-Process -Id `$p.Id -Force }
`"levou `$([int]((Get-Date) - `$t).TotalSeconds) s`""
  $script:retorno = NaSessao $quem $cod -Segundos ($seg + 60)
  if (Test-Path "$Raiz\resposta.txt") { (Get-Content "$Raiz\resposta.txt" -Raw).Trim() } else { 'sem resposta' }
}
# Janela do app como a pessoa abre, com a porta de depuracao, e um comando nela.
function AbrirApp { NaSessao qaadmin "`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; Start-Process `$N.Exe -Wait" -SemEsperar | Out-Null }
function FecharApp { Get-Process $N.Binario -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 5 }
function Js([string]$expr) {
  $t = (& bun (Join-Path $PSScriptRoot 'cdp.mjs') $expr | Out-String).Trim()
  Write-Host "js: $expr => $t"
  $t | ConvertFrom-Json
}
function Procurar([bool]$automatica) {
  $r = Js "__TAURI_INTERNALS__.invoke('procurar_atualizacao', { automatica: $("$automatica".ToLower()) })"
  "$($r.ok.situacao) $($r.ok.versao_nova)".Trim()
}
function Comando([string]$nome) { "$((Js "__TAURI_INTERNALS__.invoke('$nome', { versao: '$maior' })").erro)" }
function AppAbre([string]$quem, [string]$rotulo) {
  $t = NaSessao $quem "`$p = Start-Process `$N.Exe -PassThru; Start-Sleep 20; `"aberto: `$(-not `$p.HasExited)`"; Foto '$rotulo'; Stop-Process -Id `$p.Id -Force; Start-Sleep 3"
  Conferir "$rotulo`: app instalado segue abrindo" 'aberto' ($t -cmatch 'aberto: True') ($t -replace '\s+', ' ')
}
function Intacto([string]$rotulo) {
  $e = Estado qaadmin
  $mesmoExe = (Test-Path $N.Exe) -and (Get-FileHash $N.Exe).Hash -eq $script:hashExe
  Conferir "$rotulo`: instalacao intacta" "versao $atual, mesmo executavel" ($mesmoExe) "versao $(VersaoInstalada), igual=$mesmoExe"
  $xml = (Export-ScheduledTask -TaskName $script:tarefa -ErrorAction SilentlyContinue) -join "`n"
  Conferir "$rotulo`: historico, configuracao e aviso" 'iguais' ($e.Hashes['historico.json'] -eq $antes.Hashes['historico.json'] -and $e.Hashes['aviso.json'] -eq $antes.Hashes['aviso.json'] -and $xml -eq $script:xml -and $e.Chaves -eq 2) "chaves=$($e.Chaves) tarefa='$($e.Tarefa)'"
}
function Recusa([string]$rotulo, [string]$esperada, [string]$veio) {
  Conferir "$rotulo`: resposta do app" $esperada ($veio -eq $esperada) "$veio ($(($script:retorno -split "`n" | Where-Object { $_ -match 'levou|NAO' }) -join ' ').Trim()))"
  Start-Sleep 3
  Intacto $rotulo
}

$web = $null
try {
  Preparar (Instalador2 $atual)
  NovoUsuario qaadmin -Admin; AbrirSessao qaadmin
  # A tarefa leva o SID da conta no nome.
  $script:tarefa = "$($N.Tarefa) $((New-Object Security.Principal.NTAccount('qaadmin')).Translate([Security.Principal.SecurityIdentifier]).Value)"
  Semear qaadmin
  $antes = Estado qaadmin
  $script:hashExe = (Get-FileHash $N.Exe).Hash
  $script:xml = (Export-ScheduledTask -TaskName $script:tarefa) -join "`n"
  Conferir 'preparo' 'versao de partida, chaves, tarefa' ((VersaoInstalada) -eq $atual -and $antes.Chaves -eq 2 -and $antes.Tarefa -ne '') "versao=$(VersaoInstalada) chaves=$($antes.Chaves) tarefa=$($antes.Tarefa)"

  New-Item -ItemType Directory -Force $site | Out-Null
  Get-ChildItem $site | Remove-Item -Force
  Import-Certificate -FilePath (Join-Path $trabalho 'tls.crt') -CertStoreLocation Cert:\LocalMachine\Root | Out-Null

  # Sem servidor, pela janela do app: a procura sozinha nao estoura nem gasta a do dia.
  $consulta = Join-Path $U.qaadmin.Perfil 'AppData\Local\Varrebit\atualizacao.json'
  AbrirApp
  $v = Procurar $true
  Conferir 'sem-internet: procura automatica' 'erro, sem gravar consulta' ($v -eq 'erro' -and -not (Test-Path $consulta)) "$v, gravou=$(Test-Path $consulta)"
  $v = Procurar $false
  Conferir 'sem-internet: botao' 'erro' ($v -eq 'erro') $v
  FecharApp

  # Sem servidor: a consulta falha.
  Recusa 'sem-conexao' 'Erro' (Atualizar qaadmin)

  $servidor = Join-Path $trabalho 'servidor-qa.py'
  @'
import functools, http.server, os, socket, ssl, sys, time
site, cert, key, modo = sys.argv[1:5]
class H(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        m = open(modo).read().strip()
        if not self.path.endswith("setup.exe") or m == "ok":
            return super().do_GET()
        dados = open(os.path.join(site, "setup.exe"), "rb").read()
        self.send_response(200)
        self.send_header("Content-Length", str(len(dados)))
        self.end_headers()
        self.wfile.write(dados[:len(dados) // 2])
        self.wfile.flush()
        print("metade enviada, modo", m, flush=True)
        if m == "parado":
            time.sleep(900)
        self.close_connection = True
        self.connection.shutdown(socket.SHUT_RDWR)
httpd = http.server.ThreadingHTTPServer(("localhost", 8443), functools.partial(H, directory=site))
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(cert, key)
httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
httpd.serve_forever()
'@ | Set-Content $servidor
  Set-Content (Join-Path $trabalho 'modo.txt') 'ok' -NoNewline
  function LigarServidor { Start-Process python -PassThru -RedirectStandardOutput "$Saida\servidor.log" -RedirectStandardError "$Saida\servidor.err" -ArgumentList '-I', '-u', "`"$servidor`"", "`"$site`"", "`"$trabalho\tls.crt`"", "`"$trabalho\tls.key`"", "`"$trabalho\modo.txt`"" }
  $web = LigarServidor
  Start-Sleep 3

  $novo = Instalador2 $maior
  $assinatura = Assinar $novo 'certa' $maior
  # A consulta do dia nao foi gasta; depois de achar, a sem internet nao apaga o achado.
  Anunciar $novo $assinatura
  AbrirApp
  $v = Procurar $true
  Conferir 'consulta-do-dia: ainda valia depois do erro' "disponivel $maior" ($v -eq "disponivel $maior") $v
  Stop-Process -Id $web.Id -Force; Start-Sleep 3
  $v = Procurar $true
  Conferir 'consulta-do-dia: automatica sem internet usa a guardada' "disponivel $maior" ($v -eq "disponivel $maior") $v
  $v = Procurar $false
  Conferir 'consulta-do-dia: botao sem internet' 'erro' ($v -eq 'erro') $v
  $v = Procurar $true
  Conferir 'consulta-do-dia: o erro nao apagou o achado' "disponivel $maior" ($v -eq "disponivel $maior") $v
  $web = LigarServidor; Start-Sleep 3

  # QA: versao diferente da vista nao instala.
  $r = Js "(async () => { try { await __TAURI_INTERNALS__.invoke('instalar_atualizacao', { versao: '0.0.1' }); return 'aceitou' } catch (e) { return e.codigo } })()"
  Conferir 'versao diferente da vista: recusada sem instalar' 'atualizacao_mudou' ($r.ok -eq 'atualizacao_mudou') "$($r.ok)$($r.erro)"
  Intacto 'versao diferente da vista'
  # Analise em andamento recusa a atualizacao.
  $r = Js "(async () => { const i = __TAURI_INTERNALS__.invoke; const a = await i('iniciar_analise'); let u = 'aceitou'; try { await i('instalar_atualizacao', { versao: '$maior' }) } catch (e) { u = e.codigo } try { await i('cancelar', { operacaoId: a.analise_id }) } catch {} return u })()"
  Conferir 'analise em andamento: atualizacao recusada' 'atualizacao_bloqueada_por_operacao' ($r.ok -eq 'atualizacao_bloqueada_por_operacao') "$($r.ok)$($r.erro)"
  FecharApp

  # Atualizacao baixando recusa analise, religar e outra atualizacao.
  Anunciar $novo $assinatura 'parado'
  AbrirApp
  Js "(() => { window.__qa = __TAURI_INTERNALS__.invoke('instalar_atualizacao', { versao: '$maior' }).catch(e => e); return 'pedido' })()" | Out-Null
  Start-Sleep 8
  foreach ($c in 'iniciar_analise', 'religar_hibernacao', 'instalar_atualizacao') {
    $v = Comando $c
    Conferir "atualizacao baixando: $c recusado" 'atualizacao_em_andamento' ($v -eq 'atualizacao_em_andamento') $v
  }
  FecharApp
  Intacto 'operacoes-cruzadas'

  Anunciar $novo (Assinar $novo 'outra' $maior)
  Recusa 'assinatura-errada' 'AtualizacaoRecusada' (Atualizar qaadmin)
  $alterado = Join-Path $trabalho 'alterado.exe'
  Copy-Item $novo $alterado -Force; Add-Content $alterado -Value ([byte[]](0)) -AsByteStream
  Anunciar $alterado $assinatura
  Recusa 'arquivo-alterado' 'AtualizacaoRecusada' (Atualizar qaadmin)
  AppAbre qaadmin 'depois-das-recusas'

  Anunciar $novo $assinatura 'cortado'
  Recusa 'download-cortado' 'AtualizacaoIndisponivel' (Atualizar qaadmin)
  AppAbre qaadmin 'depois-do-corte'

  # O app e fechado com o download no meio.
  Anunciar $novo $assinatura 'parado'
  $veio = Atualizar qaadmin 30
  Conferir 'fechado-no-meio: estava baixando' 'sem resposta apos 30 s' ($veio -eq 'sem resposta' -and $script:retorno -cmatch 'NAO TERMINOU') $veio
  Intacto 'fechado-no-meio'
  AppAbre qaadmin 'depois-de-fechar-no-meio'

  # O download para e nao volta: o app desiste sozinho (limite de 10 min).
  Recusa 'download-parado' 'AtualizacaoIndisponivel' (Atualizar qaadmin 720)
  Conferir 'o servidor entregou so a metade' '4 vezes' (@(Select-String 'metade' "$Saida\servidor.log").Count -ge 4) "$(@(Select-String 'metade' "$Saida\servidor.log").Count) vezes"

  # Permissao de administrador negada: conta comum, com o Windows negando o pedido
  # (politica "negar automaticamente"; o clique em "Nao" nao da para simular aqui).
  Anunciar $novo $assinatura
  Get-Process mstsc -ErrorAction SilentlyContinue | Stop-Process -Force
  & logoff.exe $U.qaadmin.Sessao; Start-Sleep 10
  $pol = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
  $valor = (Get-ItemProperty $pol).ConsentPromptBehaviorUser
  Set-ItemProperty $pol ConsentPromptBehaviorUser 0
  NovoUsuario qacomum; AbrirSessao qacomum
  $veio = Atualizar qacomum
  Conferir 'permissao-negada: resposta do app' 'AdminNegado' ($veio -eq 'AdminNegado') $veio
  Start-Sleep 10
  $mesmoExe = (Get-FileHash $N.Exe).Hash -eq $script:hashExe
  Conferir 'permissao-negada: instalacao intacta' "versao $atual" $mesmoExe "versao $(VersaoInstalada)"
  AppAbre qacomum 'depois-de-negar'
  Set-ItemProperty $pol ConsentPromptBehaviorUser $valor
  Get-Process mstsc -ErrorAction SilentlyContinue | Stop-Process -Force
  & logoff.exe $U.qacomum.Sessao; Start-Sleep 10
  AbrirSessao qaadmin
  Intacto 'depois-da-negada'

  # Agora a atualizacao valida.
  $veio = Atualizar qaadmin
  Conferir 'valida: resposta do app' 'instalando' ($veio -eq 'instalando') $veio
  $limite = (Get-Date).AddMinutes(4)
  while ((VersaoInstalada) -ne $maior -and (Get-Date) -lt $limite) { Start-Sleep 2 }
  Start-Sleep 30
  Conferir 'valida: versao instalada' $maior ((VersaoInstalada) -eq $maior) (VersaoInstalada)
  $t = NaSessao qaadmin '$p = @(Get-Process $N.Binario -ErrorAction SilentlyContinue); "reabertos: $($p.Count)"; $p | ForEach-Object { try { $null = $_.Handle; "sem elevacao: $($null -ne $_.Path)" } catch { "sem elevacao: False" } }; Foto "valida-reaberto"; $p | Stop-Process -Force'
  Conferir 'valida: app reabre sozinho, sem elevacao' 'um processo comum' ($t -cmatch 'reabertos: 1' -and $t -cmatch 'sem elevacao: True') ($t -replace '\s+', ' ')
  $e = Estado qaadmin
  $xml = (Export-ScheduledTask -TaskName $script:tarefa -ErrorAction SilentlyContinue) -join "`n"
  Conferir 'valida: historico, configuracao e aviso' 'iguais' ($e.Hashes['historico.json'] -eq $antes.Hashes['historico.json'] -and $e.Hashes['aviso.json'] -eq $antes.Hashes['aviso.json'] -and $xml -eq $script:xml -and $e.Chaves -eq 2) "chaves=$($e.Chaves) tarefa='$($e.Tarefa)'"
  AppAbre qaadmin 'depois-de-atualizar'
  $resto = Join-Path $U.qaadmin.Perfil "AppData\Local\$($N.Identificador)\atualizacao"
  Conferir 'valida: instalador baixado nao sobra depois de abrir' 'sem pasta' (-not (Test-Path $resto)) "existe=$(Test-Path $resto)"
}
catch { Conferir 'execucao do caso' 'sem excecao' $false "$_ ($($_.InvocationInfo.PositionMessage -replace '\s+', ' '))" }
finally {
  if ($web) { Stop-Process -Id $web.Id -Force -ErrorAction SilentlyContinue }
  Copy-Item "$Raiz\*.png" $Saida -ErrorAction SilentlyContinue
  $script:Linhas | ConvertTo-Json -Depth 4 | Set-Content "$Saida\$Caso.json"
}
if ($script:Linhas | Where-Object { -not $_.ok }) { exit 1 }
exit 0
