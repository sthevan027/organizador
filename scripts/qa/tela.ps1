# A atualizacao pela TELA do app instalado, botao a botao. So roda na CI.
# O app roda como a pessoa roda: sem elevacao, na area de trabalho de um usuario.
param([Parameter(Mandatory)][string]$Fonte)
$Caso = 'tela-atualizacao'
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
function Anunciar([string]$arquivo, [string]$assinatura, [string]$modo = 'ok', [string]$versao = $maior, [string]$notas = 'Correcoes e melhorias.') {
  Copy-Item $arquivo (Join-Path $site 'setup.exe') -Force
  @{ version = $versao; notes = $notas; platforms = @{ 'windows-x86_64' = @{ url = 'https://localhost:8443/setup.exe'; signature = $assinatura } } } |
    ConvertTo-Json -Depth 5 | Set-Content (Join-Path $site 'latest.json') -Encoding utf8NoBOM
  Set-Content (Join-Path $trabalho 'modo.txt') $modo -NoNewline
}
function VersaoInstalada { if (Test-Path $N.Exe) { (Get-Item $N.Exe).VersionInfo.ProductVersion } else { 'sem app' } }

# Janela do app como a pessoa abre, com a porta de depuracao, e um comando nela.
function AbrirApp { NaSessao qaadmin "`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; Start-Process `$N.Exe -Wait" -SemEsperar | Out-Null }
function FecharApp { Get-Process $N.Binario -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 5 }
function Js([string]$expr) {
  $t = (& bun (Join-Path $PSScriptRoot 'cdp.mjs') $expr | Out-String).Trim()
  Write-Host "js: $expr => $t"
  $t | ConvertFrom-Json
}
function Foto2([string]$nome, [string]$tema = 'light', [int]$l = 900, [int]$a = 640) {
  $r = (& bun (Join-Path $PSScriptRoot 'cdp.mjs') '@foto' "$Saida\$nome.png" $tema $l $a | Out-String).Trim() | ConvertFrom-Json
  Write-Host "foto $nome ($tema ${l}x$a): sobra=$($r.ok.sobraLateral) botoesDentro=$($r.ok.botoes) fundo=$($r.ok.fundo)"
  $r.ok
}
function Tecla([string]$t) { ((& bun (Join-Path $PSScriptRoot 'cdp.mjs') '@tecla' $t | Out-String).Trim() | ConvertFrom-Json).ok }
function Tela { (Js '__t.tela()').ok }
function Clicar([string]$t) { $r = Js "__t.clica('$t')"; if (-not $r.ok) { Write-Host "BOTAO AUSENTE: $t" }; Start-Sleep 1 }
function EsperarTela([string]$t, [int]$s = 30) { [bool](Js "__t.ate('$t', $s)").ok }
function Resumo($t) { "titulo=[$($t.titulo)] botoes=[$($t.botoes -join ' | ')] alertas=[$($t.alertas -join ' ')] foco=[$($t.foco)]" }
# Abre o app sem consulta guardada do dia, como num primeiro uso.
function Reabrir { FecharApp; Remove-Item $consulta -ErrorAction SilentlyContinue; AbrirApp; Start-Sleep 8 }
function Pedidos { @(Select-String 'GET /setup.exe' "$Saida\servidor.err" -ErrorAction SilentlyContinue).Count }
function Intacto([string]$rotulo) {
  $e = Estado qaadmin
  $mesmoExe = (Test-Path $N.Exe) -and (Get-FileHash $N.Exe).Hash -eq $script:hashExe
  Conferir "$rotulo`: instalacao intacta" "versao $atual, mesmo executavel" $mesmoExe "versao $(VersaoInstalada), igual=$mesmoExe"
  $xml = (Export-ScheduledTask -TaskName $script:tarefa -ErrorAction SilentlyContinue) -join "`n"
  Conferir "$rotulo`: historico, configuracao e aviso" 'iguais' ($e.Hashes['historico.json'] -eq $antes.Hashes['historico.json'] -and $e.Hashes['aviso.json'] -eq $antes.Hashes['aviso.json'] -and $xml -eq $script:xml -and $e.Chaves -eq 2) "chaves=$($e.Chaves) tarefa='$($e.Tarefa)'"
}
# Clica em Atualizar agora e espera a mensagem de erro na tela.
function ErroNaTela([string]$rotulo, [string]$frase, [int]$s = 90, [switch]$SemClique) {
  if (-not $SemClique) { Clicar 'Atualizar agora' }
  $ok = EsperarTela $frase $s; $t = Tela
  Conferir "$rotulo`: mensagem na tela" $frase ($ok -and ($t.alertas -join ' ') -like "*$frase*") (Resumo $t)
  Conferir "$rotulo`: tela volta a funcionar" 'tentar de novo, procurar e navegacao' (($t.botoes -contains 'Tentar de novo') -and ($t.botoes -contains 'Procurar atualização') -and ($t.botoes -contains 'Início') -and $t.barra.Count -eq 0) (Resumo $t)
  Conferir "$rotulo`: foco nao se perde" 'fora do body' ($t.foco -notlike 'BODY*') $t.foco
  Foto2 "erro-$rotulo" | Out-Null
  Intacto $rotulo
}

$web = $null
try {
  Preparar (Instalador2 $atual)
  NovoUsuario qaadmin -Admin; AbrirSessao qaadmin
  $script:tarefa = "$($N.Tarefa) $((New-Object Security.Principal.NTAccount('qaadmin')).Translate([Security.Principal.SecurityIdentifier]).Value)"
  Semear qaadmin
  $antes = Estado qaadmin
  $script:hashExe = (Get-FileHash $N.Exe).Hash
  $script:xml = (Export-ScheduledTask -TaskName $script:tarefa) -join "`n"
  $consulta = Join-Path $U.qaadmin.Perfil 'AppData\Local\Varrebit\atualizacao.json'
  New-Item -ItemType Directory -Force $site | Out-Null
  Get-ChildItem $site | Remove-Item -Force
  Import-Certificate -FilePath (Join-Path $trabalho 'tls.crt') -CertStoreLocation Cert:\LocalMachine\Root | Out-Null

  # 1. Sem servidor (sem internet).
  Reabrir; $t = Tela
  Conferir 'abrir sem internet: nada aparece' 'sem aviso nem erro' ($t.alertas.Count -eq 0 -and $t.texto -notmatch 'disponível|Não consegui|Atualizar agora') (Resumo $t)
  Foto2 'inicio-sem-internet' | Out-Null
  Clicar 'Procurar atualização'; $ok = EsperarTela 'Não consegui verificar agora'; $t = Tela
  Conferir 'botao sem internet' 'Não consegui verificar agora' ($ok -and $t.botoes -contains 'Tentar de novo') (Resumo $t)

  $servidor = Join-Path $trabalho 'servidor-tela.py'
  @'
import functools, http.server, os, socket, ssl, sys, time
site, cert, key, modo = sys.argv[1:5]
class H(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        m = open(modo).read().strip()
        if not self.path.endswith("setup.exe") or m == "ok":
            return super().do_GET()
        dados = open(os.path.join(site, "setup.exe"), "rb").read()
        self.log_request(200)
        self.send_response_only(200)
        if m != "semtotal":
            self.send_header("Content-Length", str(len(dados)))
        self.end_headers()
        self.close_connection = True
        if m == "lento":
            for i in range(0, len(dados), len(dados) // 20 + 1):
                self.wfile.write(dados[i:i + len(dados) // 20 + 1]); self.wfile.flush(); time.sleep(1)
            return
        self.wfile.write(dados[:len(dados) // 2])
        self.wfile.flush()
        if m != "cortado":
            time.sleep(900)
        self.connection.shutdown(socket.SHUT_RDWR)
httpd = http.server.ThreadingHTTPServer(("localhost", 8443), functools.partial(H, directory=site))
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(cert, key)
httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
httpd.serve_forever()
'@ | Set-Content $servidor
  Set-Content (Join-Path $trabalho 'modo.txt') 'ok' -NoNewline
  function LigarServidor { Start-Process python -PassThru -RedirectStandardOutput "$Saida\servidor.log" -RedirectStandardError "$Saida\servidor.err" -ArgumentList '-I', '-u', "`"$servidor`"", "`"$site`"", "`"$trabalho\tls.crt`"", "`"$trabalho\tls.key`"", "`"$trabalho\modo.txt`"" }
  $web = LigarServidor; Start-Sleep 3
  $novo = Instalador2 $maior
  $assinatura = Assinar $novo 'certa' $maior

  # 2. Em dia.
  Anunciar (Instalador2 $atual) (Assinar (Instalador2 $atual) 'certa' $atual) 'ok' $atual
  Reabrir; $t = Tela
  Conferir 'abrir em dia: nada aparece' 'sem aviso' ($t.alertas.Count -eq 0 -and $t.texto -notmatch 'disponível|Atualizar agora' -and $t.texto -match "Versão $atual") (Resumo $t)
  Clicar 'Procurar atualização'; $ok = EsperarTela 'Você já está na versão mais nova'
  Conferir 'botao em dia' 'Você já está na versão mais nova.' $ok (Resumo (Tela))

  # 3. Versao nova, novidades com marcacao e endereco.
  $notas = "Linha um`n<a href=`"https://exemplo.invalid`">clique</a> <img src=x onerror=`"window.__qaxss=1`">`nhttps://exemplo.invalid/pagina [link](https://exemplo.invalid) " + ('texto longo ' * 60)
  Anunciar $novo $assinatura 'ok' $maior $notas
  Reabrir; $ok = EsperarTela "Versão $maior disponível"; $t = Tela
  Conferir 'abrir com versao nova: aviso no Inicio' "Versão $maior disponível" ($ok -and $t.botoes -contains 'Atualizar agora' -and $t.botoes -contains 'Depois' -and $t.botoes -contains 'Analisar o disco') (Resumo $t)
  $n2 = (Js "(() => { const n = document.querySelector('.novidades'); return { filhos: n.children.length, texto: n.textContent.slice(0, 120), xss: window.__qaxss ?? null, links: document.querySelectorAll('a').length, imgs: n.querySelectorAll('img').length } })()").ok
  Conferir 'novidades: texto puro' 'sem elementos, sem link, nada executado' ($n2.filhos -eq 0 -and $n2.links -eq 0 -and $n2.imgs -eq 0 -and $null -eq $n2.xss -and $n2.texto -like '*<a href=*') "filhos=$($n2.filhos) links=$($n2.links) xss=$($n2.xss)"
  Start-Sleep 20
  Conferir 'sem clique nada e baixado' 'nenhum pedido do instalador' ((Pedidos) -eq 0) "pedidos=$(Pedidos)"
  $medidas = foreach ($c in @(@('claro', 'light', 900, 640), @('escuro', 'dark', 900, 640), @('minimo', 'light', 720, 480), @('minimo-escuro', 'dark', 720, 480), @('estreito', 'light', 360, 640))) { Foto2 "aviso-$($c[0])" $c[1] $c[2] $c[3] }
  Conferir 'aviso: claro, escuro e estreito' 'sem rolagem lateral, botoes dentro, fundo muda' (@($medidas | Where-Object { $_.sobraLateral -gt 0 -or -not $_.botoes }).Count -eq 0 -and $medidas[0].fundo -ne $medidas[1].fundo) (($medidas | ForEach-Object { "$($_.sobraLateral)/$($_.botoes)" }) -join ' ')

  # Teclado: Tab ate "Depois", Enter esconde e o foco vai para o titulo.
  $vistos = @(); foreach ($i in 1..15) { $f = Tecla 'Tab'; $vistos += "$($f.texto) {$($f.contorno)}"; if ($f.texto -eq 'Depois') { break } }
  Conferir 'teclado: Tab alcanca Atualizar agora e Depois com foco visivel' 'os dois, com contorno' ($f.texto -eq 'Depois' -and ($vistos -match '^Atualizar agora \{(?!none)') -and $f.contorno -notlike 'none*') ($vistos -join ' ; ')
  Tecla 'Enter' | Out-Null; Start-Sleep 1; $t = Tela
  Conferir 'Depois: aviso some e foco vai ao titulo' 'sem aviso, foco no H1' ($t.botoes -notcontains 'Atualizar agora' -and $t.foco -like 'H1*') (Resumo $t)

  # 4a. Recusada (outra chave), iniciada pelo teclado.
  Anunciar $novo (Assinar $novo 'outra' $maior) 'ok'
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  foreach ($i in 1..15) { $f = Tecla 'Tab'; if ($f.texto -eq 'Atualizar agora') { break } }
  Tecla 'Enter' | Out-Null
  ErroNaTela 'recusada' 'O arquivo baixado não passou na conferência. Nada foi instalado.' -SemClique
  foreach ($c in @(@('escuro', 'dark', 900, 640), @('minimo', 'light', 720, 480), @('estreito', 'light', 360, 640))) { Foto2 "tela-erro-$($c[0])" $c[1] $c[2] $c[3] | Out-Null }

  # 4b. Indisponivel: servidor some depois do aviso; e download cortado.
  Anunciar $novo $assinatura
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  Stop-Process -Id $web.Id -Force; Start-Sleep 3
  ErroNaTela 'indisponivel' 'Não deu para baixar a atualização.'
  $web = LigarServidor; Start-Sleep 3
  Anunciar $novo $assinatura 'cortado'
  Clicar 'Tentar de novo'
  ErroNaTela 'cortado' 'Não deu para baixar a atualização.' -SemClique

  # 4c. Ja em andamento e operacao em andamento (o motor responde; a tela tem de explicar).
  Anunciar $novo $assinatura 'parado'
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  Js "(() => { __TAURI_INTERNALS__.invoke('instalar_atualizacao', { versao: '$maior' }).catch(() => {}); return 1 })()" | Out-Null
  Start-Sleep 5
  Clicar 'Atualizar agora'
  ErroNaTela 'em-andamento' 'Uma atualização está sendo instalada.' 30 -SemClique
  # Com atualizacao rodando por fora, a tela nao deixa comecar analise.
  Clicar 'Início'; Clicar 'Analisar o disco'; Start-Sleep 4; $t = Tela
  Conferir 'atualizando: Analisar o disco nao comeca analise' 'recusa explicada' ($t.texto -match 'Uma atualização está sendo instalada') "$(Resumo $t) texto=$($t.texto)"
  Foto2 'analisar-durante-atualizacao' | Out-Null

  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  Js "__TAURI_INTERNALS__.invoke('iniciar_analise')" | Out-Null
  Clicar 'Atualizar agora'
  ErroNaTela 'operacao-em-andamento' 'Espere terminar e tente de novo.' 30 -SemClique

  # 5a. Analise em andamento pela tela: procurar e atualizar ficam desligados, com o motivo.
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  $r = (Js "(async () => { __t.clica('Analisar o disco'); await __t.ate('espere a análise', 10); const b = __t.botoes(); const clicou = __t.clica('Procurar atualização'); await new Promise(r => setTimeout(r, 500)); const depois = document.querySelector('h1')?.innerText; let e = 'aceitou'; try { await __TAURI_INTERNALS__.invoke('instalar_atualizacao', { versao: '$maior' }) } catch (x) { e = x.codigo } return { b, depois, e, texto: document.querySelector('main').innerText } })()").ok
  Conferir 'analise pela tela: atualizacao desligada' '[off], motivo, recusa do motor' (($r.b -contains 'Procurar atualização [off]') -and $r.texto -match 'espere a análise terminar' -and $r.depois -ne 'Atualização' -and $r.e -eq 'atualizacao_bloqueada_por_operacao') "botoes=$($r.b -join '|') titulo=$($r.depois) motor=$($r.e)"

  # 3b. Barra de progresso com total e sem total.
  Anunciar $novo $assinatura 'parado'
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  Clicar 'Atualizar agora'; Start-Sleep 5; $t = Tela
  Conferir 'barra com total' 'valor e maximo, metade' ($t.barra.Count -eq 1 -and $null -ne $t.barra[0].max -and [double]$t.barra[0].agora -gt 0 -and [double]$t.barra[0].agora -lt [double]$t.barra[0].max) "$($t.barra | ConvertTo-Json -Compress) :: $($t.texto)"
  Conferir 'durante o download: sem caminho para analise ou limpeza' 'sem navegacao e sem botoes' (@($t.botoes).Count -eq 0) (Resumo $t)
  Foto2 'baixando-com-total' | Out-Null; Foto2 'baixando-com-total-escuro' 'dark' 720 480 | Out-Null
  Anunciar $novo $assinatura 'semtotal'
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  Clicar 'Atualizar agora'; Start-Sleep 5; $t = Tela
  Conferir 'barra sem total' 'sem numero inventado' ($t.barra.Count -eq 1 -and $t.barra[0].classe -match 'sem-total' -and $null -eq $t.barra[0].agora) "$($t.barra | ConvertTo-Json -Compress) :: $($t.texto)"
  Foto2 'baixando-sem-total' | Out-Null

  # 4d. Administrador negado, conta comum, pela tela.
  FecharApp
  Anunciar $novo $assinatura
  Get-Process mstsc -ErrorAction SilentlyContinue | Stop-Process -Force
  & logoff.exe $U.qaadmin.Sessao; Start-Sleep 10
  $pol = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
  $valor = (Get-ItemProperty $pol).ConsentPromptBehaviorUser
  Set-ItemProperty $pol ConsentPromptBehaviorUser 0
  NovoUsuario qacomum; AbrirSessao qacomum
  NaSessao qacomum "`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; Start-Process `$N.Exe -Wait" -SemEsperar | Out-Null
  Start-Sleep 10; EsperarTela "Versão $maior disponível" | Out-Null
  Clicar 'Atualizar agora'; $ok = EsperarTela 'Você não deu permissão ao Windows.' 90; $t = Tela
  Conferir 'admin negado: mensagem e tela volta' 'mensagem, tentar de novo, navegacao' ($ok -and $t.botoes -contains 'Tentar de novo' -and $t.botoes -contains 'Início' -and (Get-FileHash $N.Exe).Hash -eq $script:hashExe) (Resumo $t)
  Foto2 'erro-admin-negado' | Out-Null
  FecharApp
  Set-ItemProperty $pol ConsentPromptBehaviorUser $valor
  Get-Process mstsc -ErrorAction SilentlyContinue | Stop-Process -Force
  & logoff.exe $U.qacomum.Sessao; Start-Sleep 10
  AbrirSessao qaadmin

  # 5b. Limpeza em andamento pela tela (maquina descartavel).
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  NaSessao qaadmin '$d = Join-Path $env:TEMP "qa-lixo"; New-Item -ItemType Directory -Force $d | Out-Null; 1..20000 | ForEach-Object { $f = Join-Path $d "$_.tmp"; [IO.File]::WriteAllText($f, "x"); [IO.File]::SetLastWriteTime($f, (Get-Date).AddDays(-30)) }; "semeado"' -Segundos 300 | Out-Null
  Clicar 'Analisar o disco'; $ok = EsperarTela 'Limpar selecionados' 600
  $sel = (Js "(async () => { const c = [...document.querySelectorAll('input[type=checkbox]')].filter(c => !c.disabled && !c.checked); c.forEach(x => { if (!x.checked && !x.disabled) x.click() }); await new Promise(r => setTimeout(r, 2000)); __t.clica('Limpar selecionados'); await new Promise(r => setTimeout(r, 4000)); return { n: c.length, b: __t.botoes() } })()").ok
  Write-Host "selecionados=$($sel.n) botoes=$($sel.b -join ' | ')"
  Foto2 'confirmacao' | Out-Null
  $r = (Js "(async () => { let bt; for (let i = 0; i < 60; i++) { bt = document.querySelector('button.perigo'); if (bt && !bt.disabled) break; await new Promise(r => setTimeout(r, 500)) } if (!bt || bt.disabled) return { semBotao: __t.botoes() }; bt.click(); await new Promise(r => setTimeout(r, 500)); const ps = document.querySelectorAll('button.perigo'); if (ps.length > 1) ps[ps.length - 1].click(); await __t.ate('espere a limpeza', 10); const b = __t.botoes(); __t.clica('Procurar atualização'); await new Promise(r => setTimeout(r, 300)); const h = document.querySelector('h1')?.innerText; let e = 'aceitou'; try { await __TAURI_INTERNALS__.invoke('instalar_atualizacao', { versao: '$maior' }) } catch (x) { e = x.codigo } return { b, h, e, texto: document.querySelector('main').innerText } })()").ok
  Conferir 'limpeza pela tela: atualizacao desligada' 'motivo, sem sair da limpeza, recusa do motor' ($r.texto -match 'espere a limpeza terminar' -and ($r.b -contains 'Procurar atualização [off]') -and $r.h -ne 'Atualização' -and $r.e -eq 'atualizacao_bloqueada_por_operacao') "titulo=$($r.h) motor=$($r.e) botoes=$($r.b -join '|') $($r.semBotao -join '|')"
  Foto2 'limpando' | Out-Null
  FecharApp

  # 8. Atualizacao de verdade pelo botao da tela.
  Anunciar $novo $assinatura 'lento'
  $antes = Estado qaadmin; $script:xml = (Export-ScheduledTask -TaskName $script:tarefa) -join "`n"
  Reabrir; EsperarTela "Versão $maior disponível" | Out-Null
  Clicar 'Atualizar agora'
  Start-Sleep 4; $t1 = Tela; Start-Sleep 6; $t2 = Tela
  Conferir 'barra avanca durante o download' 'cresce' ([double]$t2.barra[0].agora -gt [double]$t1.barra[0].agora) "$($t1.barra[0].agora) -> $($t2.barra[0].agora) de $($t2.barra[0].max)"
  $limite = (Get-Date).AddMinutes(5)
  while ((VersaoInstalada) -ne $maior -and (Get-Date) -lt $limite) { Start-Sleep 2 }
  Start-Sleep 40
  Conferir 'botao da tela: atualiza de verdade' $maior ((VersaoInstalada) -eq $maior) (VersaoInstalada)
  $t = NaSessao qaadmin '$p = @(Get-Process $N.Binario -ErrorAction SilentlyContinue); "reabertos: $($p.Count)"; Foto "tela-reaberta"; $p | Stop-Process -Force'
  Conferir 'botao da tela: app reabre sozinho' 'um processo' ($t -cmatch 'reabertos: 1') ($t -replace '\s+', ' ')
  $e = Estado qaadmin
  $xml = (Export-ScheduledTask -TaskName $script:tarefa -ErrorAction SilentlyContinue) -join "`n"
  Conferir 'botao da tela: historico, configuracao e aviso' 'iguais' ($e.Hashes['historico.json'] -eq $antes.Hashes['historico.json'] -and $e.Hashes['aviso.json'] -eq $antes.Hashes['aviso.json'] -and $xml -eq $script:xml -and $e.Chaves -eq 2) "chaves=$($e.Chaves) tarefa='$($e.Tarefa)'"
  Reabrir; $t = Tela
  Conferir 'depois de atualizar: versao nova na tela e sem aviso' "Versão $maior, sem aviso" ($t.texto -match "Versão $maior" -and $t.texto -notmatch 'disponível|Atualizar agora') (Resumo $t)
  Foto2 'depois-de-atualizar' | Out-Null
  FecharApp

  # 9. Passo do Get-FileHash como esta escrito no guia, no Windows PowerShell 5.1.
  Push-Location $trabalho
  $h = (powershell.exe -NoProfile -Command "`$Host.UI.RawUI.BufferSize = New-Object Management.Automation.Host.Size(120, 300); Get-FileHash .\Varrebit_${atual}_x64-setup.exe" | Out-String)
  $certo = (Get-FileHash ".\Varrebit_${atual}_x64-setup.exe").Hash
  Pop-Location
  Write-Host $h
  Conferir 'Get-FileHash do guia mostra o codigo inteiro' 'SHA256 completo visivel' ($h -match $certo -and $h -match 'SHA256') ($h -replace '\s+', ' ')
}
catch { Conferir 'execucao do caso' 'sem excecao' $false "$_ ($($_.InvocationInfo.PositionMessage -replace '\s+', ' '))" }
finally {
  if ($web) { Stop-Process -Id $web.Id -Force -ErrorAction SilentlyContinue }
  Copy-Item "$Raiz\*.png" $Saida -ErrorAction SilentlyContinue
  $script:Linhas | ConvertTo-Json -Depth 4 | Set-Content "$Saida\$Caso.json"
}
if ($script:Linhas | Where-Object { -not $_.ok }) { exit 1 }
exit 0
