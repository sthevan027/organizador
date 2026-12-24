# O comando do guia de instalacao para tirar o aviso semanal. So na CI (maquina descartavel).
param([Parameter(Mandatory)][string]$Instalador)
. (Join-Path $PSScriptRoot 'comum.ps1')

$env:QA_SAIDA = $Saida
$script:Falhas = 0
$script:Logado = $null
# Copiado do guia; so o -Confirm:$false foi acrescentado, para nao parar na pergunta.
$Comando = 'Get-ScheduledTask -TaskName "Varrebit - Aviso semanal*" | Unregister-ScheduledTask -Confirm:$false'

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
function Ligar([string]$quem) {
  Entrar $quem
  Fechar
  $env:QA_QUEM = $quem
  NaSessao $quem "`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; Start-Process `$N.Exe -Wait" -SemEsperar | Out-Null
  & bun (Join-Path $PSScriptRoot 'historico.mjs') liga 0 2>&1 | Out-Host
  if ($LASTEXITCODE) { $script:Falhas++; Write-Host "FALHOU | tela | $quem liga" }
  Fechar
}
function Tem([string]$nome) {
  $sid = (New-Object Security.Principal.NTAccount($nome)).Translate([Security.Principal.SecurityIdentifier]).Value
  [bool](Get-ScheduledTask -TaskPath '\' -TaskName "$($N.Tarefa) $sid" -ErrorAction SilentlyContinue)
}
function RodarComando([string]$quem) {
  Entrar $quem
  $t = NaSessao $quem ("(whoami /groups | Select-String 'Mandatory Label').Line.Trim()`n`$ErrorActionPreference='Stop'`n" + $Comando + "`n'comando terminou'")
  Conferir "comando como $quem" 'termina sem erro e sem elevar' ($t -cmatch 'comando terminou' -and $t -cnotmatch 'ERRO' -and $t -match 'Medium Mandatory') (($t -split "`n" | Where-Object { $_ -match 'Mandatory|ERRO|terminou' }) -join ' ').Trim()
}

try {
  Preparar $Instalador
  Nota "instalador $((Get-FileHash $Instalador).Hash)"
  NovoUsuario qaadmin -Admin; NovoUsuario qacomum
  Ligar qacomum
  Ligar qaadmin
  Conferir 'preparo' 'as duas contas com tarefa' ((Tem qacomum) -and (Tem qaadmin)) "comum=$(Tem qacomum) admin=$(Tem qaadmin)"

  # Com o app instalado, conta de administrador sem elevar: tira so a propria.
  RodarComando qaadmin
  Conferir 'app instalado, conta administradora' 'sai a propria, a outra fica' (-not (Tem qaadmin) -and (Tem qacomum)) "admin=$(Tem qaadmin) comum=$(Tem qacomum)"

  # O caso do guia: outro desinstala e a tarefa da conta comum sobra.
  NaSessao qaadmin "Start-Process `$N.Desinstalador -ArgumentList '/S' -Wait; 'fim'" -Elevado -Segundos 320 | Out-Null
  EsperarSaida
  ConferirProgramaSaiu
  Conferir 'depois de outra conta desinstalar' 'tarefa da comum sobra' (Tem qacomum) "comum=$(Tem qacomum)"
  RodarComando qacomum
  Conferir 'conta comum, depois de desinstalado' 'tarefa sai' (-not (Tem qacomum)) "comum=$(Tem qacomum)"
}
catch { Conferir 'execucao do caso' 'sem excecao' $false "$_ ($($_.InvocationInfo.PositionMessage -replace '\s+', ' '))" }
finally {
  Copy-Item "$Raiz\*.png" $Saida -ErrorAction SilentlyContinue
  $script:Linhas | ConvertTo-Json -Depth 4 | Set-Content "$Saida\guia.json"
}
$ruins = @($script:Linhas | Where-Object { -not $_.ok }).Count + $script:Falhas
Write-Host "FIM | cenarios ou itens com falha: $ruins de $(@($script:Linhas).Count) itens"
if ($ruins) { exit 1 }
exit 0
