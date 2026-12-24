param(
  [Parameter(Mandatory)][string]$Caso,
  [Parameter(Mandatory)][string]$Instalador,
  [string]$InstaladorNovo
)
. (Join-Path $PSScriptRoot 'comum.ps1')
# A tarefa leva o SID da conta no nome; nas versoes antigas, o nome e fixo.
function NomeDaTarefaDe([string]$nome) {
  $com = "$($N.Tarefa) $((New-Object Security.Principal.NTAccount($nome)).Translate([Security.Principal.SecurityIdentifier]).Value)"
  if (Get-ScheduledTask -TaskPath '\' -TaskName $com -ErrorAction SilentlyContinue) { $com } else { $N.Tarefa }
}

# Administrador com UAC ligado, cada um com a sua area de trabalho.
function AdminPronto {
  Preparar $Instalador
  NovoUsuario qaadmin -Admin; AbrirSessao qaadmin
  NaSessao qaadmin 'whoami /groups | Select-String "Mandatory Label"' | Out-Null
  Semear qaadmin
  $e = Estado qaadmin
  Conferir 'preparo' 'tres pastas, chaves e tarefa' ($e.Pastas.Count -eq 3 -and $e.Chaves -eq 2 -and $e.Tarefa -ne '') "pastas=$($e.Pastas.Count) chaves=$($e.Chaves) tarefa=$($e.Tarefa)"
}
function Desinstalar([string]$quem, [bool]$apagar) {
  $t = NaSessao $quem "DesinstalarPelaTela `$$apagar '$Caso'" -Elevado -Segundos 320
  EsperarSaida
  Conferir 'desinstalador termina' 'sem erro nem travamento' ($t -cnotmatch 'ERRO') (($t -split "`n" | Where-Object { $_ -cmatch 'fim|ERRO' }) -join ' ').Trim()
  return $t
}
function ConferirApagou($e) {
  Conferir 'dados apagados' 'nenhuma pasta' ($e.Pastas.Count -eq 0) "pastas: $($e.Pastas -join ',')"
}
function ConferirFicou($e) {
  Conferir 'dados mantidos' 'as tres pastas' ($e.Pastas.Count -eq 3) "pastas: $($e.Pastas -join ',')"
}
function ConferirAvisoSaiu($e) {
  Conferir 'aviso semanal removido' 'sem tarefa nem chaves' ($e.Tarefa -eq '' -and $e.Chaves -eq 0) "tarefa='$($e.Tarefa)' chaves=$($e.Chaves)"
}
function ConferirMensagem([string]$t, [bool]$deve) {
  $apareceu = $t -cmatch 'MENSAGEM'
  Conferir 'mensagem de dados que ficaram' $(if ($deve) { 'aparece' } else { 'nao aparece' }) ($apareceu -eq $deve) $(if ($apareceu) { 'apareceu' } else { 'nao apareceu' })
}

try {
  switch ($Caso) {
    'admin-apagando' {
      AdminPronto
      $t = Desinstalar qaadmin $true
      $e = Estado qaadmin
      ConferirProgramaSaiu; ConferirApagou $e; ConferirAvisoSaiu $e; ConferirMensagem $t $false
    }
    'admin-mantendo' {
      AdminPronto
      $antes = Estado qaadmin
      $t = Desinstalar qaadmin $false
      $e = Estado qaadmin
      ConferirProgramaSaiu; ConferirFicou $e; ConferirAvisoSaiu $e; ConferirMensagem $t $false
      Conferir 'historico intacto' 'mesmo conteudo' ($e.Hashes['historico.json'] -eq $antes.Hashes['historico.json']) 'comparado por hash'
    }
    # Conta comum com a area de trabalho; o desinstalador roda com OUTRO administrador,
    # elevado, na sessao dela (o que o pedido de senha do Windows produz).
    'comum-outro-admin' {
      Preparar $Instalador
      NovoUsuario qacomum; NovoUsuario qaoutro -Admin
      AbrirSessao qacomum
      Semear qacomum
      # Dados e chaves do administrador, que nao podem ser tocados.
      $outro = PastasDe $U.qaoutro.Perfil
      $psexec = "$env:RUNNER_TEMP\PsExec64.exe"
      Invoke-WebRequest https://live.sysinternals.com/PsExec64.exe -OutFile $psexec
      $ass = Get-AuthenticodeSignature $psexec
      if ($ass.Status -ne 'Valid' -or $ass.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation(,|$)') { throw "PsExec64 sem assinatura valida da Microsoft: $($ass.Status)" }
      Nota "PsExec64: assinatura $($ass.Status), $($ass.SignerCertificate.Subject)"
      $cred = @('-accepteula', '-nobanner', '-u', "$env:COMPUTERNAME\qaoutro", '-p', $U.qaoutro.Senha, '-h')
      $mk = "`$d=@(`"`$env:LOCALAPPDATA\$($N.PastaDados)`",`"`$env:LOCALAPPDATA\$($N.Identificador)`",`"`$env:APPDATA\$($N.Identificador)`"); foreach(`$x in `$d){New-Item -ItemType Directory -Force `$x|Out-Null; Set-Content (Join-Path `$x 'historico.json') '[]'}; New-Item -Force 'HKCU:\Software\Classes\$($N.Protocolo)'|Out-Null"
      Set-Content "$Raiz\admin-semeia.ps1" $mk
      & $psexec @cred -i $U.qacomum.Sessao powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$Raiz\admin-semeia.ps1"
      Set-Content "$Raiz\admin-le.ps1" "Set-Content '$Raiz\admin-chave.txt' (Test-Path 'HKCU:\Software\Classes\$($N.Protocolo)')"
      $antes = Estado qacomum
      Conferir 'preparo do administrador' 'as tres pastas' ((PastasDe $U.qaoutro.Perfil).Values.Where({ Test-Path $_ }).Count -eq 3) 'pastas do outro administrador criadas'
      Conferir 'preparo' 'conta comum com pastas e tarefa' ($antes.Pastas.Count -eq 3 -and $antes.Tarefa -ne '') "pastas=$($antes.Pastas.Count) tarefa=$($antes.Tarefa)"
      Set-Content "$Raiz\admin-desinstala.ps1" "`$N = Get-Content '$Raiz\nomes.json' -Raw | ConvertFrom-Json; . '$Raiz\sessao-lib.ps1'; DesinstalarPelaTela `$true '$Caso' *> '$Raiz\admin.log'"
      & $psexec @cred -i $U.qacomum.Sessao powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$Raiz\admin-desinstala.ps1"
      $t = Get-Content "$Raiz\admin.log" -Raw; Write-Host $t
      EsperarSaida
      $e = Estado qacomum; $a = Estado qaoutro
      & $psexec @cred -i $U.qacomum.Sessao powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$Raiz\admin-le.ps1"
      $chave = (Get-Content "$Raiz\admin-chave.txt" -Raw).Trim()
      Conferir 'desinstalador termina' 'sem erro' ($t -cnotmatch 'ERRO') 'ver log'
      ConferirProgramaSaiu; ConferirApagou $e; ConferirAvisoSaiu $e; ConferirMensagem $t $false
      Conferir 'pastas do administrador intactas' 'as tres' ($a.Pastas.Count -eq 3) "pastas=$($a.Pastas.Count)"
      # Quem digitou a senha e a conta que desinstala: as chaves dela saem (esta no guia).
      "NOTA | chaves do administrador que digitou a senha presentes=$chave"
    }
    'executar-como-admin' {
      AdminPronto
      NaSessao qaadmin "`$k='HKCU:\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers'; New-Item -Force `$k | Out-Null; Set-ItemProperty `$k `$N.Exe '~ RUNASADMIN'; 'marcado'" | Out-Null
      $t = Desinstalar qaadmin $true
      $e = Estado qaadmin
      ConferirProgramaSaiu; ConferirFicou $e; ConferirAvisoSaiu $e; ConferirMensagem $t $true
    }
    # A sessao do proprio executor tem o shell ja elevado: o mesmo token que um
    # administrador recebe com o controle de conta desligado.
    'shell-elevado' {
      Preparar $Instalador
      $eu = $env:USERNAME
      $U[$eu] = @{ Nome = $eu; Perfil = $env:USERPROFILE }
      NaSessao $eu 'whoami /groups | Select-String "Mandatory Label"' | Out-Null
      Semear $eu
      $antes = Estado $eu
      $t = Desinstalar $eu $true
      $e = Estado $eu
      ConferirProgramaSaiu; ConferirFicou $e; ConferirAvisoSaiu $e; ConferirMensagem $t $true
    }
    # Sem area de trabalho: desinstalacao a partir da sessao 0, como SYSTEM.
    { $_ -in 'sem-area-sistema', 'sem-area-sem-explorer' } {
      AdminPronto
      $antes = Estado qaadmin
      if ($Caso -eq 'sem-area-sistema') {
        $a = New-ScheduledTaskAction -Execute $N.Desinstalador -Argument '/S /DELETEAPPDATA'
        Register-ScheduledTask -TaskName qa-sistema -Action $a -User 'SYSTEM' -RunLevel Highest | Out-Null
        Start-ScheduledTask -TaskName qa-sistema
        EsperarSaida
      }
      else {
        # O Windows reabre o explorer sozinho: desliga o reinicio antes de fechar.
        Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon' AutoRestartShell 0
        Get-Process explorer -IncludeUserName | Where-Object UserName -like '*\qaadmin' | Stop-Process -Force
        Start-Sleep 5
        $vivo = @(Get-Process explorer -IncludeUserName -ErrorAction SilentlyContinue | Where-Object UserName -like '*\qaadmin')
        Conferir 'sem area de trabalho' 'explorer fechado' ($vivo.Count -eq 0) "explorer: $($vivo.Count)"
        NaSessao qaadmin 'Start-Process $N.Desinstalador -ArgumentList "/S","/DELETEAPPDATA" -Wait; "saiu"' -Elevado | Out-Null
        EsperarSaida
      }
      $e = Estado qaadmin
      ConferirProgramaSaiu; ConferirFicou $e
      if ($Caso -eq 'sem-area-sistema') {
        # docs/instalacao.md: como SYSTEM saem as tarefas; as chaves de cada pessoa ficam.
        Conferir 'aviso semanal como SYSTEM' 'sem tarefa, chaves da pessoa ficam' ($e.Tarefa -eq '' -and $e.Chaves -eq $antes.Chaves) "tarefa='$($e.Tarefa)' chaves=$($e.Chaves) antes=$($antes.Chaves)"
      }
      else { ConferirAvisoSaiu $e }
      Conferir 'conteudo intacto' 'historico igual' ($e.Hashes['historico.json'] -eq $antes.Hashes['historico.json']) 'comparado por hash'
    }
    'mensagem-arquivo-preso' {
      AdminPronto
      NaSessao qaadmin "`$f=[IO.File]::Open((Join-Path `$env:LOCALAPPDATA (`$N.PastaDados + '\historico.json')),'Open','Read','None'); 'preso'; Start-Sleep 600" -SemEsperar | Out-Null
      Start-Sleep 8
      $t = Desinstalar qaadmin $true
      $e = Estado qaadmin
      ConferirProgramaSaiu; ConferirAvisoSaiu $e; ConferirMensagem $t $true
      Conferir 'arquivo preso fica' 'pasta de dados presente' ($e.Pastas -contains 'dados') "pastas: $($e.Pastas -join ',')"
    }
    # O app de verdade, suspenso assim que o desinstalador o chama: nao termina nunca.
    'espera-30s' {
      AdminPronto
      NaSessao qaadmin @'
$limite = (Get-Date).AddMinutes(5)
while ((Get-Date) -lt $limite) {
  $p = [Diagnostics.Process]::GetProcessesByName($N.Binario)
  if ($p.Count) { [void][Win]::NtSuspendProcess($p[0].Handle); Set-Content C:\Users\Public\qa\suspenso $p[0].Id; "suspenso $($p[0].Id)"; Start-Sleep 600 }
  Start-Sleep -Milliseconds 5
}
'@ -Elevado -SemEsperar | Out-Null
      Start-Sleep 8
      $t = Desinstalar qaadmin $true
      Conferir 'app ficou suspenso' 'sim' (Test-Path "$Raiz\suspenso") "$(Test-Path "$Raiz\suspenso")"
      $seg = if ($t -match 'MENSAGEM apos (\d+) s') { [int]$Matches[1] } else { -1 }
      Conferir 'espera completa antes da mensagem' 'entre 30 e 60 s' ($seg -ge 30 -and $seg -le 60) "$seg s"
      ConferirProgramaSaiu
      $e = Estado qaadmin
      ConferirAvisoSaiu $e
    }
    'atualizacao' {
      AdminPronto
      $antes = Estado qaadmin
      $v1 = (Get-Item $N.Exe).VersionInfo.ProductVersion
      $xml = Export-ScheduledTask -TaskName (NomeDaTarefaDe qaadmin)
      NaSessao qaadmin "`$p = Start-Process '$InstaladorNovo' -ArgumentList '/P','/UPDATE' -Verb RunAs -Wait -PassThru; `"saiu `$(`$p.ExitCode)`"" -Elevado | Out-Null
      $v2 = (Get-Item $N.Exe).VersionInfo.ProductVersion
      Conferir 'versao trocada' 'versao nova' ($v1 -ne $v2) "$v1 -> $v2"
      $e = Estado qaadmin
      foreach ($passo in 'depois de atualizar', 'depois de abrir o app novo') {
        ConferirFicou $e
        Conferir "historico e configuracao $passo" 'iguais' ($e.Hashes['historico.json'] -eq $antes.Hashes['historico.json'] -and $e.Hashes['aviso.json'] -eq $antes.Hashes['aviso.json']) 'comparado por hash'
        $mesmo = $e.Tarefa -ne '' -and (Export-ScheduledTask -TaskName (NomeDaTarefaDe qaadmin)) -eq $xml
        Conferir "aviso semanal $passo" 'mesma tarefa e chaves' ($mesmo -and $e.Chaves -eq 2) "tarefa='$($e.Tarefa)' igual=$mesmo chaves=$($e.Chaves)"
        if ($passo -eq 'depois de atualizar') {
          NaSessao qaadmin '$p = Start-Process $N.Exe -PassThru; Start-Sleep 25; "aberto: $(-not $p.HasExited)"; Foto "atualizacao-app"; Stop-Process -Id $p.Id -Force' | Out-Null
          $e = Estado qaadmin
        }
      }
    }
    'juncoes' {
      AdminPronto
      $p = PastasDe $U.qaadmin.Perfil
      $i = 0
      foreach ($k in $p.Keys) {
        $destino = "C:\qa-destino\$k"
        New-Item -ItemType Directory -Force "$destino\sub" | Out-Null
        foreach ($f in 'historico.json', 'aviso.json', 'outro.txt', 'sub\outro.txt') { Set-Content "$destino\$f" 'guardar' }
        Remove-Item -Recurse -Force $p[$k]
        # Uma juncao, um atalho simbolico de pasta, outra juncao.
        New-Item -ItemType $(if ($k -eq 'local') { 'SymbolicLink' } else { 'Junction' }) -Path $p[$k] -Target $destino | Out-Null
      }
      & icacls.exe C:\qa-destino /grant '*S-1-1-0:(OI)(CI)F' /T | Out-Null
      $t = Desinstalar qaadmin $true
      ConferirProgramaSaiu
      $faltam = @(foreach ($k in $p.Keys) { foreach ($f in 'historico.json', 'aviso.json', 'outro.txt', 'sub\outro.txt') { if (-not (Test-Path "C:\qa-destino\$k\$f")) { "$k\$f" } } })
      Conferir 'destino das juncoes intacto' 'todos os 12 arquivos' ($faltam.Count -eq 0) "faltam: $($faltam -join ',')"
      $links = @($p.Keys | Where-Object { Test-Path $p[$_] })
      Conferir 'os atalhos ficam como estavam' 'tres' ($links.Count -eq 3) ($links -join ',')
      ConferirMensagem $t $false
    }
    # Extra: duas contas no mesmo computador e o nome unico da tarefa.
    'duas-contas' {
      AdminPronto
      NovoUsuario qacomum; 
      $antes = Estado qaadmin
      # Segunda conta liga o aviso (sem area de trabalho propria ao mesmo tempo).
      Get-Process mstsc -ErrorAction SilentlyContinue | Stop-Process -Force
      & logoff.exe $U.qaadmin.Sessao; Start-Sleep 10
      AbrirSessao qacomum
      Semear qacomum
      $b = Estado qacomum
      Conferir 'segunda conta liga o aviso' 'tarefa da segunda conta' ($b.Tarefa -like '*qacomum*') "tarefa de: '$($b.Tarefa)'"
    }
    # O Organizador de teste antigo e o app novo juntos: desinstalar um nao toca no outro.
    { $_ -in 'antigo-sai', 'novo-sai' } {
      $novo = $N
      $antigo = MontarNomes 'Organizador' 'organizador' 'com.sthevandev.organizador' 'testes-antigo.exe'
      Preparar $Instalador
      Usar $antigo; Preparar "$env:QA_ARTEFATOS\antigo-setup.exe"
      NovoUsuario qaadmin -Admin; AbrirSessao qaadmin
      foreach ($app in $antigo, $novo) {
        Usar $app; Semear qaadmin
        $e = Estado qaadmin
        Conferir "preparo $($app.Produto)" 'tres pastas, chaves e tarefa' ($e.Pastas.Count -eq 3 -and $e.Chaves -eq 2 -and $e.Tarefa -ne '') "pastas=$($e.Pastas.Count) chaves=$($e.Chaves) tarefa=$($e.Tarefa)"
      }
      $sai, $fica = if ($Caso -eq 'antigo-sai') { $antigo, $novo } else { $novo, $antigo }
      function Retrato {
        $e = Estado qaadmin
        $arq = (Get-ChildItem $N.Pasta -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.Name)=$((Get-FileHash $_.FullName).Hash)" }) -join ';'
        $dados = (PastasDe $U.qaadmin.Perfil).Values | ForEach-Object { Get-ChildItem $_ -File -Recurse -ErrorAction SilentlyContinue | Where-Object Name -in 'historico.json', 'aviso.json', 'arquivo.txt' | ForEach-Object { "$($_.Name)=$((Get-FileHash $_.FullName).Hash)" } }
        [pscustomobject]@{ Arquivos = $arq; Dados = $dados -join ';'; Pastas = $e.Pastas.Count; Chaves = $e.Chaves; Tarefa = (Export-ScheduledTask -TaskName (NomeDaTarefaDe qaadmin) -ErrorAction SilentlyContinue) -join "`n" }
      }
      Usar $fica; $antes = Retrato
      Usar $sai
      $t = Desinstalar qaadmin $true
      $e = Estado qaadmin
      ConferirProgramaSaiu; ConferirApagou $e; ConferirAvisoSaiu $e; ConferirMensagem $t $false
      Usar $fica; $depois = Retrato
      foreach ($c in 'Arquivos', 'Dados', 'Pastas', 'Chaves', 'Tarefa') {
        Conferir "$($fica.Produto) intacto: $c" 'igual a antes' ($depois.$c -and $antes.$c -eq $depois.$c) 'comparado antes e depois'
      }
      NaSessao qaadmin '$p = Start-Process $N.Exe -PassThru; Start-Sleep 20; "aberto: $(-not $p.HasExited)"; Foto "outro-app"; Stop-Process -Id $p.Id -Force' | Out-Null
    }
    default { throw "caso desconhecido: $Caso" }
  }
}
catch { Conferir 'execucao do caso' 'sem excecao' $false "$_ ($($_.InvocationInfo.PositionMessage -replace '\s+', ' '))" }
finally {
  Copy-Item "$Raiz\*.png" $Saida -ErrorAction SilentlyContinue
  $script:Linhas | ConvertTo-Json -Depth 4 | Set-Content "$Saida\$Caso.json"
}
if ($script:Linhas | Where-Object { -not $_.ok }) { exit 1 }
exit 0
