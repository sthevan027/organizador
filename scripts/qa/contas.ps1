# Historico e aviso semanal por conta, no app instalado. So na CI (maquina descartavel).
param([Parameter(Mandatory)][string]$Instalador, [Parameter(Mandatory)][ValidateSet('contas', 'sistema')][string]$Caso)
. (Join-Path $PSScriptRoot 'comum.ps1')

$env:QA_SAIDA = $Saida
$env:QA_SEM_AVISO_D = '1'
$script:Falhas = 0
$script:Logado = $null

function Fechar {
  Get-Process -Name $N.Binario, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep 5
}
function Entrar([string]$nome) {
  if ($script:Logado -eq $nome) { return }
  if ($script:Logado) {
    Get-Process mstsc -ErrorAction SilentlyContinue | Stop-Process -Force
    & logoff.exe $U[$script:Logado].Sessao; Start-Sleep 15
  }
  AbrirSessao $nome
  $script:Logado = $nome
}
# Abre o app instalado na sessao da conta, com a porta de depuracao do WebView2.
function Rodar([string]$quem, [string]$cenario, [int]$qtd = 0) {
  Entrar $quem
  Fechar
  $env:QA_QUEM = $quem
  Write-Host "--- $quem : $cenario $qtd"
  NaSessao $quem "`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; Start-Process `$N.Exe -Wait" -SemEsperar | Out-Null
  & bun (Join-Path $PSScriptRoot 'historico.mjs') $cenario $qtd 2>&1 | Tee-Object -FilePath "$Saida\telas.log" -Append | Out-Host
  if ($LASTEXITCODE) { $script:Falhas++; Write-Host "FALHOU | tela | $quem $cenario $qtd" }
  Fechar
}
function Sid([string]$nome) { (New-Object Security.Principal.NTAccount($nome)).Translate([Security.Principal.SecurityIdentifier]).Value }
function NomeDaTarefa([string]$nome) { "$($N.Tarefa) $(Sid $nome)" }
function XmlDaTarefa([string]$nome) {
  if (Get-ScheduledTask -TaskPath '\' -TaskName (NomeDaTarefa $nome) -ErrorAction SilentlyContinue) { (Export-ScheduledTask -TaskPath '\' -TaskName (NomeDaTarefa $nome)) -join "`n" } else { '' }
}
function TodasAsTarefas { @(Get-ScheduledTask -TaskPath '\' -TaskName "$($N.Tarefa)*" -ErrorAction SilentlyContinue | ForEach-Object TaskName) }
# As duas chaves do usuario ficam em UsrClass.dat, carregado so com a conta conectada.
function Chaves([string]$nome) {
  $base = "HKU\$(Sid $nome)_Classes"
  & reg.exe query $base *> $null
  $carregado = $false
  if ($LASTEXITCODE) {
    $base = "HKU\qa_$nome"
    & reg.exe load $base "$($U[$nome].Perfil)\AppData\Local\Microsoft\Windows\UsrClass.dat" *> $null
    if ($LASTEXITCODE) { throw "nao consegui ler o registro de $nome" }
    $carregado = $true
  }
  $quantas = 0
  foreach ($k in "$($N.Protocolo)", "AppUserModelId\$($N.Identificador)") { & reg.exe query "$base\$k" *> $null; if (-not $LASTEXITCODE) { $quantas++ } }
  if ($carregado) { & reg.exe unload $base *> $null }
  $quantas
}
function Retrato([string]$nome) {
  $dados = "$($U[$nome].Perfil)\AppData\Local\$($N.PastaDados)"
  $h = @{}
  foreach ($f in 'historico.json', 'aviso.json') { $h[$f] = if (Test-Path "$dados\$f") { (Get-FileHash "$dados\$f").Hash } else { '' } }
  $r = [pscustomobject]@{ Xml = (XmlDaTarefa $nome); Chaves = (Chaves $nome); Historico = $h['historico.json']; Aviso = $h['aviso.json'] }
  Write-Host "retrato de $nome : tarefa=$([bool]$r.Xml) chaves=$($r.Chaves) historico=$([bool]$r.Historico) aviso=$([bool]$r.Aviso) | tarefas no computador: $((TodasAsTarefas) -join ' ; ')"
  $r
}
function ConferirLigado([string]$nome) {
  $r = Retrato $nome
  $t = Get-ScheduledTask -TaskPath '\' -TaskName (NomeDaTarefa $nome) -ErrorAction SilentlyContinue
  Conferir "aviso de $nome ligado" 'tarefa com o SID da conta e duas chaves' ($r.Xml -ne '' -and $r.Chaves -eq 2) "tarefa='$(if ($t) { $t.TaskName })' de='$(if ($t) { $t.Principal.UserId })' chaves=$($r.Chaves)"
  $r
}
function ConferirIgual([string]$nome, $antes, [string]$quando) {
  $d = Retrato $nome
  $ok = $d.Xml -ne '' -and $d.Xml -eq $antes.Xml -and $d.Chaves -eq $antes.Chaves -and $d.Historico -eq $antes.Historico -and $d.Aviso -eq $antes.Aviso
  Conferir "conta $nome intacta $quando" 'mesma tarefa, chaves e arquivos' $ok "tarefa igual=$($d.Xml -eq $antes.Xml) chaves=$($d.Chaves) historico igual=$($d.Historico -eq $antes.Historico) aviso igual=$($d.Aviso -eq $antes.Aviso)"
}
function GravarHistorico([string]$quem, [int]$qtd) {
  $pasta = "$($U[$quem].Perfil)\AppData\Local\$($N.PastaDados)"
  New-Item -ItemType Directory -Force $pasta | Out-Null
  $base = [datetime]::new(2026, 1, 1, 12, 0, 0, [DateTimeKind]::Utc)
  $lista = 0..($qtd - 1) | ForEach-Object {
    $b = [int64]($_ + 1) * 1000000
    $q = $base.AddDays($_).ToString('yyyy-MM-ddTHH:mm:ssZ')
    [ordered]@{
      limpeza_id = "limpeza_qa_$_"; analise_id = "analise_qa_$_"; estado = 'concluida'
      iniciada_em = $q; terminada_em = $q
      bytes_anunciados = $b; bytes_liberados = $b; bytes_enviados_lixeira = 0; bytes_nao_apagados = 0
      apagados = @([ordered]@{ codigo = 'temporarios_usuario'; item_pai = $null; destino = 'definitivo'; arquivos_apagados = 1; bytes_liberados = $b; bytes_enviados_lixeira = 0 })
      pulados = @(); erros = @()
    }
  }
  ConvertTo-Json @($lista) -Depth 6 -Compress | Set-Content "$pasta\historico.json"
  & icacls.exe $pasta /grant "*$(Sid $quem):(OI)(CI)M" /T | Out-Null
}

try {
  Preparar $Instalador
  Nota "instalador $((Get-FileHash $Instalador).Hash)"
  NovoUsuario qaadmin -Admin; NovoUsuario qacomum

  if ($Caso -eq 'contas') {
    # Um historico antigo no D: (1 limpeza inventada): o app nao pode ler nem mexer.
    Conferir 'maquina tem disco D:' 'sim' (Test-Path 'D:\') "$(Test-Path 'D:\')"
    $emD = "D:\$($N.PastaDados)"
    New-Item -ItemType Directory -Force $emD | Out-Null
    $velho = '[{"limpeza_id":"limpeza_d","analise_id":"analise_d","estado":"concluida","iniciada_em":"2026-06-01T12:00:00Z","terminada_em":"2026-06-01T12:00:00Z","bytes_anunciados":9,"bytes_liberados":9,"bytes_enviados_lixeira":0,"bytes_nao_apagados":0,"apagados":[],"pulados":[],"erros":[]}]'
    Set-Content "$emD\historico.json" $velho
    & icacls.exe $emD /grant '*S-1-5-32-545:(OI)(CI)M' /T | Out-Null
    $hashD = (Get-FileHash "$emD\historico.json").Hash
    function ConferirD([string]$quando) {
      $arqs = @(Get-ChildItem $emD -Recurse -Force | ForEach-Object Name)
      Conferir "nada foi para o D: $quando" 'so o arquivo antigo, sem mudanca' ($arqs.Count -eq 1 -and (Get-FileHash "$emD\historico.json").Hash -eq $hashD) "em ${emD}: $($arqs -join ',')"
    }

    Rodar qacomum zero
    $comum = $U.qacomum.Perfil
    NaSessao qacomum @'
$d = Join-Path $env:LOCALAPPDATA 'Temp\qa-velho'; New-Item -ItemType Directory -Force $d | Out-Null
1..3 | ForEach-Object { $f = Join-Path $d "velho$_.tmp"; [IO.File]::WriteAllBytes($f, [byte[]]::new(1MB)); $i = Get-Item $f; $i.CreationTime = $i.LastWriteTime = $i.LastAccessTime = (Get-Date).AddDays(-30) }
Set-Content (Join-Path $d 'novo.tmp') 'fica'
'semeado'
'@ | Out-Null
    $teste = "$comum\AppData\Local\Temp\qa-velho"
    Rodar qacomum limpeza
    $velhos = @(Get-ChildItem $teste -Filter 'velho*' -ErrorAction SilentlyContinue).Count
    Conferir 'limpeza de verdade' '3 velhos apagados, novo fica' ($velhos -eq 0 -and (Test-Path "$teste\novo.tmp")) "velhos=$velhos novo=$(Test-Path "$teste\novo.tmp")"
    $arq = "$comum\AppData\Local\$($N.PastaDados)\historico.json"
    Conferir 'historico na pasta da conta' 'arquivo existe' (Test-Path $arq) $arq
    if (Test-Path $arq) { Copy-Item $arq "$Saida\historico-da-limpeza.json" }
    ConferirD 'depois da limpeza'
    Rodar qacomum reaberto
    foreach ($qtd in 20, 21, 45) { GravarHistorico qacomum $qtd; Rodar qacomum muitas $qtd }
    ConferirD 'depois de paginar'

    Rodar qacomum liga
    $c = ConferirLigado qacomum
    # A outra conta nao ve o historico da primeira e liga o proprio aviso.
    Rodar qaadmin zero
    Rodar qaadmin liga
    $a = ConferirLigado qaadmin
    Conferir 'duas tarefas, uma por conta' 'duas' ((TodasAsTarefas).Count -eq 2) ((TodasAsTarefas) -join ' ; ')
    ConferirIgual qacomum $c 'depois de a outra ligar'
    Rodar qaadmin desliga
    $r = Retrato qaadmin
    Conferir 'desligar tira so o proprio' 'sem tarefa nem chaves' ($r.Xml -eq '' -and $r.Chaves -eq 0) "tarefa=$([bool]$r.Xml) chaves=$($r.Chaves)"
    ConferirIgual qacomum $c 'depois de a outra desligar'
    Rodar qaadmin liga
    $a = ConferirLigado qaadmin
    Rodar qacomum desliga
    $r = Retrato qacomum
    Conferir 'desligar na outra conta' 'sem tarefa nem chaves' ($r.Xml -eq '' -and $r.Chaves -eq 0) "tarefa=$([bool]$r.Xml) chaves=$($r.Chaves)"
    ConferirIgual qaadmin $a 'depois de a comum desligar'
    Rodar qacomum liga
    $c = ConferirLigado qacomum

    Entrar qaadmin
    GravarHistorico qaadmin 1
    $t = NaSessao qaadmin "DesinstalarPelaTela `$true '$Caso'" -Elevado -Segundos 320
    EsperarSaida
    Conferir 'desinstalador termina' 'sem erro' ($t -cnotmatch 'ERRO') (($t -split "`n" | Where-Object { $_ -cmatch 'fim|ERRO|MENSAGEM' }) -join ' ').Trim()
    ConferirProgramaSaiu
    $r = Retrato qaadmin
    Conferir 'tarefa e chaves de quem desinstalou' 'saem' ($r.Xml -eq '' -and $r.Chaves -eq 0) "tarefa=$([bool]$r.Xml) chaves=$($r.Chaves)"
    $pa = "$($U.qaadmin.Perfil)\AppData\Local\$($N.PastaDados)"
    Conferir 'apagar dados leva o historico da conta' 'sem historico nem aviso' ($r.Historico -eq '' -and $r.Aviso -eq '') "pasta=$(Test-Path $pa)"
    ConferirIgual qacomum $c 'depois da desinstalacao'
    ConferirD 'depois da desinstalacao'
  }
  else {
    Rodar qacomum liga
    $c = ConferirLigado qacomum
    Rodar qaadmin liga
    $a = ConferirLigado qaadmin
    Conferir 'duas tarefas antes' 'duas' ((TodasAsTarefas).Count -eq 2) ((TodasAsTarefas) -join ' ; ')
    # Como uma ferramenta de gestao: SYSTEM, sessao 0, silencioso.
    $acao = New-ScheduledTaskAction -Execute $N.Desinstalador -Argument '/S'
    Register-ScheduledTask -TaskName qa-sistema -Action $acao -User 'SYSTEM' -RunLevel Highest | Out-Null
    Start-ScheduledTask -TaskName qa-sistema
    EsperarSaida
    ConferirProgramaSaiu
    Conferir 'como SYSTEM saem as tarefas de todas' 'nenhuma' ((TodasAsTarefas).Count -eq 0) "ficaram: $((TodasAsTarefas) -join ' ; ')"
    foreach ($par in @(@('qaadmin', $a), @('qacomum', $c))) {
      $r = Retrato $par[0]
      Conferir "chaves de $($par[0]) ficam" 'as duas' ($r.Chaves -eq 2) "chaves=$($r.Chaves)"
      Conferir "aviso.json de $($par[0]) fica" 'igual' ($r.Aviso -ne '' -and $r.Aviso -eq $par[1].Aviso) "existe=$([bool]$r.Aviso) igual=$($r.Aviso -eq $par[1].Aviso)"
    }
  }
}
catch { Conferir 'execucao do caso' 'sem excecao' $false "$_ ($($_.InvocationInfo.PositionMessage -replace '\s+', ' '))" }
finally {
  Copy-Item "$Raiz\*.png" $Saida -ErrorAction SilentlyContinue
  $script:Linhas | ConvertTo-Json -Depth 4 | Set-Content "$Saida\$Caso.json"
}
$ruins = @($script:Linhas | Where-Object { -not $_.ok }).Count + $script:Falhas
Write-Host "FIM | cenarios ou itens com falha: $ruins de $(@($script:Linhas).Count) itens"
if ($ruins) { exit 1 }
exit 0
