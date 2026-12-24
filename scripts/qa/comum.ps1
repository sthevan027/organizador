# Funcoes dos casos do instalador. So roda na CI (maquina descartavel do GitHub).
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Recusado: so roda na CI.' }

# Nomes: vem do tauri.conf.json do ramo testado; o que nao esta la, por variavel.
$conf = Get-Content (Join-Path $PSScriptRoot '..\..\src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
function Nome([string]$var, [string]$padrao) { $v = [Environment]::GetEnvironmentVariable($var); if ($v) { $v } else { $padrao } }
function MontarNomes([string]$produto, [string]$binario, [string]$identificador, [string]$testes = 'testes.exe') {
  $m = @{ Produto = $produto; Binario = $binario; Identificador = $identificador; Testes = $testes; PastaDados = $produto }
  $m.Tarefa = "$produto - Aviso semanal"
  $m.Protocolo = "$binario-aviso"
  $m.Variavel = "$($produto.ToUpper())_EXE_INSTALADO"
  $m.Pasta = Join-Path $env:ProgramFiles $produto
  $m.Exe = Join-Path $m.Pasta "$binario.exe"
  $m.Desinstalador = Join-Path $m.Pasta 'uninstall.exe'
  $m
}
$N = MontarNomes (Nome QA_PRODUTO $conf.productName) (Nome QA_BINARIO $conf.mainBinaryName) (Nome QA_IDENTIFICADOR $conf.identifier)
# Troca os nomes em uso (caso com o app antigo e o novo no mesmo computador).
function Usar($nomes) { $script:N = $nomes; $script:N | ConvertTo-Json | Set-Content "$Raiz\nomes.json" }

$Raiz = 'C:\Users\Public\qa'        # trocas entre as sessoes
$Saida = Join-Path $env:RUNNER_TEMP 'resultado'
New-Item -ItemType Directory -Force $Raiz, $Saida | Out-Null
& icacls.exe $Raiz /grant '*S-1-1-0:(OI)(CI)F' | Out-Null

$script:Linhas = @()
function Conferir([string]$item, [string]$esperado, [bool]$ok, [string]$obtido) {
  $script:Linhas += [pscustomobject]@{ caso = $Caso; item = $item; esperado = $esperado; obtido = $obtido; ok = $ok }
  Write-Host ("{0} | {1} | esperado: {2} | obtido: {3}" -f $(if ($ok) { 'OK  ' } else { 'FALHOU' }), $item, $esperado, $obtido)
}
function Nota([string]$m) { Write-Host "NOTA | $m" }

$U = @{}
function NovoUsuario([string]$nome, [switch]$Admin) {
  $senha = 'Aa1!' + [guid]::NewGuid().ToString('N').Substring(0, 12)
  New-LocalUser -Name $nome -Password (ConvertTo-SecureString $senha -AsPlainText -Force) | Out-Null
  Add-LocalGroupMember -Group 'Users' -Member $nome -ErrorAction SilentlyContinue
  if ($Admin) { Add-LocalGroupMember -Group 'Administrators' -Member $nome }
  $U[$nome] = @{ Nome = $nome; Senha = $senha; Perfil = "C:\Users\$nome"; Sessao = $null }
}

# Sessao com area de trabalho, por conexao remota da maquina para ela mesma.
function AbrirSessao([string]$nome) {
  $ts = 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server'
  Set-ItemProperty $ts fDenyTSConnections 0
  Set-ItemProperty "$ts\WinStations\RDP-Tcp" UserAuthentication 0
  Start-Service TermService
  Add-LocalGroupMember -Group 'Remote Desktop Users' -Member $nome -ErrorAction SilentlyContinue
  $cliente = 'HKCU:\Software\Microsoft\Terminal Server Client'
  New-Item -Force $cliente | Out-Null
  Set-ItemProperty $cliente AuthenticationLevelOverride 0 -Type DWord
  & cmdkey.exe /generic:TERMSRV/127.0.0.2 /user:"$env:COMPUTERNAME\$nome" /pass:$($U[$nome].Senha) | Out-Null
  Start-Process mstsc.exe -ArgumentList '/v:127.0.0.2', '/w:1280', '/h:800'
  $limite = (Get-Date).AddMinutes(3)
  do {
    Start-Sleep -Seconds 3
    $e = Get-Process explorer -IncludeUserName -ErrorAction SilentlyContinue | Where-Object { $_.UserName -like "*\$nome" } | Select-Object -First 1
  } while (-not $e -and (Get-Date) -lt $limite)
  if (-not $e) { & query.exe session; throw "sem area de trabalho para $nome" }
  $U[$nome].Sessao = $e.SessionId
  Start-Sleep -Seconds 20   # o perfil novo termina de montar
}

# Roda um trecho de PowerShell dentro da sessao de um usuario conectado e devolve a saida.
function NaSessao([string]$nome, [string]$codigo, [switch]$Elevado, [int]$Segundos = 300, [switch]$SemEsperar) {
  $id = [guid]::NewGuid().ToString('N').Substring(0, 8)
  $ps1 = "$Raiz\$id.ps1"; $log = "$Raiz\$id.log"; $fim = "$Raiz\$id.fim"
  $cab = "`$N = Get-Content '$Raiz\nomes.json' -Raw | ConvertFrom-Json; `$env:GITHUB_ACTIONS='true'; . '$Raiz\sessao-lib.ps1'"
  Set-Content $ps1 "$cab`ntry {`n$codigo`n} catch { `"ERRO: `$_`" } finally { Set-Content '$fim' 1 }" -Encoding UTF8
  $acao = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c powershell.exe -NoProfile -ExecutionPolicy Bypass -File $ps1 > $log 2>&1"
  $quem = if ($Elevado) { New-ScheduledTaskPrincipal -UserId $nome -LogonType Interactive -RunLevel Highest }
  else { New-ScheduledTaskPrincipal -UserId $nome -LogonType Interactive }
  Register-ScheduledTask -TaskName "qa-$id" -Action $acao -Principal $quem | Out-Null
  Start-ScheduledTask -TaskName "qa-$id"
  if ($SemEsperar) { return @{ Log = $log; Fim = $fim } }
  Esperar @{ Log = $log; Fim = $fim } $Segundos
}
function Esperar($h, [int]$Segundos = 300) {
  $limite = (Get-Date).AddSeconds($Segundos)
  while (-not (Test-Path $h.Fim) -and (Get-Date) -lt $limite) { Start-Sleep -Milliseconds 500 }
  $t = if (Test-Path $h.Log) { Get-Content $h.Log -Raw } else { '' }
  if (-not (Test-Path $h.Fim)) { $t += "`nERRO: nao terminou em $Segundos s" }
  Write-Host $t
  return $t
}

function Preparar([string]$instalador) {
  $N | ConvertTo-Json | Set-Content "$Raiz\nomes.json"
  Copy-Item (Join-Path $PSScriptRoot 'sessao-lib.ps1') $Raiz
  Copy-Item "$env:QA_ARTEFATOS\testes*.exe" $Raiz
  $p = Start-Process -FilePath $instalador -ArgumentList '/S' -Wait -PassThru
  if ($p.ExitCode -ne 0 -or -not (Test-Path $N.Exe)) { throw "instalacao falhou: $($p.ExitCode)" }
}

# Usa o app de verdade como o usuario (cria as pastas do navegador), liga o aviso
# pelo codigo do app e grava um historico.
function Semear([string]$nome, [switch]$SemAviso) {
  $cod = @"
`$p = Start-Process `$N.Exe -PassThru; Start-Sleep 25
"app aberto: `$(-not `$p.HasExited)"
Stop-Process -Id `$p.Id -Force -ErrorAction SilentlyContinue; Start-Sleep 4
`$d = Join-Path `$env:LOCALAPPDATA `$N.PastaDados
New-Item -ItemType Directory -Force `$d | Out-Null
Set-Content (Join-Path `$d 'historico.json') '[]'
foreach (`$r in `$env:LOCALAPPDATA, `$env:APPDATA) { `$x = Join-Path `$r "`$(`$N.Identificador)\sub"; New-Item -ItemType Directory -Force `$x | Out-Null; Set-Content (Join-Path `$x 'arquivo.txt') 'x' }
"@
  if (-not $SemAviso) {
    $cod += @"

Set-Item "env:`$(`$N.Variavel)" `$N.Exe
& (Join-Path '$Raiz' `$N.Testes) real_instalacao_liga_o_aviso --include-ignored 2>&1 | Select-String 'test result|panicked|FAILED' -Context 0,4
"@
  }
  NaSessao $nome $cod | Out-Null
}

function PastasDe([string]$perfil) {
  [ordered]@{
    dados   = Join-Path $perfil "AppData\Local\$($N.PastaDados)"
    local   = Join-Path $perfil "AppData\Local\$($N.Identificador)"
    roaming = Join-Path $perfil "AppData\Roaming\$($N.Identificador)"
  }
}
# Retrato do que e do usuario: pastas, chaves e a tarefa.
function Estado([string]$nome) {
  $p = PastasDe $U[$nome].Perfil
  $sid = (New-Object Security.Principal.NTAccount($nome)).Translate([Security.Principal.SecurityIdentifier]).Value
  $chaves = @("Software\Classes\$($N.Protocolo)", "Software\Classes\AppUserModelId\$($N.Identificador)") |
    Where-Object { Test-Path "Registry::HKEY_USERS\$sid\$_" }
  # A tarefa tem o nome fixo ou, nas versoes novas, o SID da conta no fim.
  $t = Get-ScheduledTask -TaskName "$($N.Tarefa) $sid" -TaskPath '\' -ErrorAction SilentlyContinue
  if (-not $t) { $t = Get-ScheduledTask -TaskName $N.Tarefa -TaskPath '\' -ErrorAction SilentlyContinue }
  $ha = @{}
  foreach ($f in 'historico.json', 'aviso.json') {
    $c = Join-Path $p.dados $f
    if (Test-Path $c) { try { $ha[$f] = (Get-FileHash $c -ErrorAction Stop).Hash } catch { $ha[$f] = 'preso por outro processo' } }
  }
  $e = [pscustomobject]@{
    Pastas = @($p.Keys | Where-Object { Test-Path $p[$_] })
    Chaves = @($chaves).Count
    Tarefa = if (-not $t) { '' } elseif ($t.Principal.UserId -like 'S-1-*') { (New-Object Security.Principal.SecurityIdentifier($t.Principal.UserId)).Translate([Security.Principal.NTAccount]).Value } else { "$($t.Principal.UserId)" }
    Hashes = $ha
  }
  Write-Host "estado de $nome : pastas=[$($e.Pastas -join ',')] chaves=$($e.Chaves) tarefa='$($e.Tarefa)' arquivos=[$($ha.Keys -join ',')]"
  return $e
}

function ProcessosDoDesinstalador {
  Get-Process | Where-Object { $_.Name -match '^(Un|Au)(_.*)?$|^uninstall$' -or $_.Path -like '*\~nsu*' }
}
function EsperarSaida {
  $limite = (Get-Date).AddMinutes(3)
  while ((Test-Path $N.Pasta) -and (Get-Date) -lt $limite) { Start-Sleep 2 }
  Start-Sleep 5
}
function ConferirProgramaSaiu {
  $resto = if (Test-Path $N.Pasta) { (Get-ChildItem $N.Pasta -Force | ForEach-Object Name) -join ',' } else { '' }
  Conferir 'programa removido' 'sem pasta em Program Files' (-not (Test-Path $N.Pasta)) "$(if (Test-Path $N.Pasta) { "ficou: $resto" } else { 'removido' })"
  $vivos = @(@(Get-Process -Name "$($N.Binario)*" -ErrorAction SilentlyContinue) + @(ProcessosDoDesinstalador) | ForEach-Object Name)
  Conferir 'nenhum processo sobra' 'nenhum' ($vivos.Count -eq 0) ($vivos -join ',')
}
