<#
  Passos do teste de instalar e desinstalar. SO RODA NA CI (maquina descartavel do
  GitHub, ja com administrador): instala de verdade em Program Files, mexe no
  Agendador e no Registro. Em qualquer outro computador ele se recusa a rodar.

  Uso (pela CI):
    testar-instalador.ps1 -Passo instalar -Instalador <setup.exe>
    testar-instalador.ps1 -Passo semear
    testar-instalador.ps1 -Passo desinstalar [-ApagarDados] [-ComAppAberto] [-SemApp] [-Janela] [-ComoSistema]
    testar-instalador.ps1 -Passo usuario-comum
    testar-instalador.ps1 -Passo restos [-ApagarDados] [-SemApp]
    testar-instalador.ps1 -Passo recusa -Instalador <setup.exe>
    testar-instalador.ps1 -Passo redirecionar
    testar-instalador.ps1 -Passo conferir-redirecionada
    testar-instalador.ps1 -Passo duas-contas -Teste <binario de teste>
    testar-instalador.ps1 -Passo conferir-contas

  A CI roda como administrador. Com administrador o app nao apaga os dados na
  desinstalacao: eles ficam e aparece o aviso. O apagamento e conferido a parte,
  com um usuario comum criado so para o teste (usuario-comum).
#>
param(
  [Parameter(Mandatory)][ValidateSet('instalar', 'desinstalar', 'restos', 'recusa', 'redirecionar', 'conferir-redirecionada', 'semear', 'usuario-comum', 'duas-contas', 'conferir-contas')][string]$Passo,
  [string]$Instalador,
  [string]$Teste,
  [switch]$ApagarDados,
  [switch]$ComAppAberto,
  # O app nao pode ser aberto na desinstalacao: os dados pedidos ficam.
  [switch]$SemApp,
  # Desinstala com a janela de progresso (/P) e confere o aviso na tela.
  [switch]$Janela,
  # Desinstala como SYSTEM, com tarefas de aviso de outras contas registradas.
  [switch]$ComoSistema
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
  Write-Host 'Recusado: este teste instala e desinstala de verdade e so roda na CI.'
  exit 2
}

$pasta = Join-Path $env:ProgramFiles 'Varrebit'
$exe = Join-Path $pasta 'varrebit.exe'
$ajudante = Join-Path $pasta 'varrebit-ajudante.exe'
$tarefa = 'Varrebit - Aviso semanal'
$dados = Join-Path $env:LOCALAPPDATA 'Varrebit'
$erros = New-Object System.Collections.Generic.List[string]
function Erro([string]$m) { Write-Host "FALHOU: $m"; $erros.Add($m) }

function ChavesDeProgramas {
  $bases = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'
  )
  foreach ($b in $bases) {
    if (Test-Path $b) {
      Get-ChildItem $b | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath
        if ($p.DisplayName -eq 'Varrebit') { $_ }
      }
    }
  }
}

function Atalhos {
  $pastas = @('CommonPrograms', 'Programs', 'CommonDesktopDirectory', 'Desktop') |
    ForEach-Object { [Environment]::GetFolderPath($_) } | Where-Object { $_ -and (Test-Path $_) }
  foreach ($p in $pastas) {
    Get-ChildItem $p -Filter 'Varrebit*.lnk' -Recurse -ErrorAction SilentlyContinue
  }
}

function TarefaExiste {
  return ((TarefasDoAviso).Count -gt 0)
}

function ChavesDoAviso {
  foreach ($k in @(
      'HKCU:\Software\Classes\varrebit-aviso',
      'HKCU:\Software\Classes\AppUserModelId\com.sthevandev.varrebit')) {
    if (Test-Path $k) { $k }
  }
}

function ChaveDoInstalador {
  foreach ($base in @('HKLM:\SOFTWARE', 'HKLM:\SOFTWARE\WOW6432Node', 'HKCU:\SOFTWARE')) {
    Get-ChildItem $base -ErrorAction SilentlyContinue | ForEach-Object {
      $sub = Join-Path $_.PSPath 'Varrebit'
      if (Test-Path $sub) { $sub }
    }
  }
}

# Sem isto o processo novo herda as variaveis de quem roda o teste.
function ComoUsuario([string]$programa, [string]$argumentos, [switch]$Saida) {
  $perfil = Join-Path $env:SystemDrive "Users\$nome"
  $i = [Diagnostics.ProcessStartInfo]::new($programa, $argumentos)
  $i.UserName = $nome
  $i.Password = $senha
  $i.Domain = $env:COMPUTERNAME
  $i.LoadUserProfile = $true
  $i.UseShellExecute = $false
  $i.WorkingDirectory = $env:SystemRoot
  $i.RedirectStandardOutput = [bool]$Saida
  $i.RedirectStandardError = [bool]$Saida
  $i.Environment['USERNAME'] = $nome
  $i.Environment['USERDOMAIN'] = $env:COMPUTERNAME
  $i.Environment['USERPROFILE'] = $perfil
  $i.Environment['LOCALAPPDATA'] = Join-Path $perfil 'AppData\Local'
  $i.Environment['APPDATA'] = Join-Path $perfil 'AppData\Roaming'
  $i.Environment['TEMP'] = Join-Path $perfil 'AppData\Local\Temp'
  $i.Environment['TMP'] = Join-Path $perfil 'AppData\Local\Temp'
  [Diagnostics.Process]::Start($i)
}

# Tarefas do aviso no Agendador, de qualquer conta.
function TarefasDoAviso {
  @(Get-ScheduledTask -TaskPath '\' -TaskName "$tarefa*" -ErrorAction SilentlyContinue)
}

# Procura a caixa de aviso do desinstalador pelo texto e aperta OK.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Aviso {
  delegate bool Volta(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Volta f, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr pai, Volta f, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string Fechar(string trecho) {
    string achado = null;
    EnumWindows((janela, a) => {
      EnumChildWindows(janela, (filha, b) => {
        var s = new StringBuilder(2048);
        GetWindowText(filha, s, s.Capacity);
        if (s.ToString().Contains(trecho)) {
          achado = s.ToString();
          PostMessage(janela, 0x0111, (IntPtr)1, IntPtr.Zero); // WM_COMMAND, IDOK
        }
        return achado == null;
      }, IntPtr.Zero);
      return achado == null;
    }, IntPtr.Zero);
    return achado;
  }
}
'@


$doNavegador = @("$env:APPDATA\com.sthevandev.varrebit", "$env:LOCALAPPDATA\com.sthevandev.varrebit")
# Pasta redirecionada -> para onde ela aponta.
$n = 0
$redirecionadas = foreach ($link in @($dados) + $doNavegador) {
  $n++
  @{ Link = $link; Destino = Join-Path $env:RUNNER_TEMP "destino-$n" }
}
$guardados = @('aviso.json', 'historico.json', 'outro.txt', 'sub\outro.txt')

switch ($Passo) {
  'recusa' {
    function Recusar([string]$destino) {
      $p = Start-Process -FilePath $Instalador -ArgumentList '/S', "/D=$destino" -Wait -PassThru
      Write-Host "$destino : instalador saiu com codigo $($p.ExitCode)"
      if ($p.ExitCode -ne 2) { Erro "$destino : esperava codigo 2, veio $($p.ExitCode)" }
      if (Test-Path (Join-Path $destino 'varrebit.exe')) { Erro "arquivos foram copiados para $destino" }
    }
    $nova = 'C:\varrebit-fora'
    Recusar $nova
    if (Test-Path $nova) { Erro 'a pasta criada pelo instalador ficou' }

    $cheia = 'C:\varrebit-fora-cheia'
    New-Item -ItemType Directory -Force $cheia | Out-Null
    Set-Content (Join-Path $cheia 'guardar.txt') 'guardar'
    Recusar $cheia
    if ((Get-Content (Join-Path $cheia 'guardar.txt') -ErrorAction SilentlyContinue) -ne 'guardar') { Erro 'a pasta com arquivo mudou' }

    # Juncao para pasta vazia e para pasta com arquivo: ficam o atalho e o destino.
    foreach ($caso in 'vazio', 'cheio') {
      $destino = "C:\varrebit-destino-$caso"
      $juncao = "C:\varrebit-juncao-$caso"
      New-Item -ItemType Directory -Force $destino | Out-Null
      if ($caso -eq 'cheio') { Set-Content (Join-Path $destino 'guardar.txt') 'guardar' }
      New-Item -ItemType Junction -Path $juncao -Target $destino | Out-Null
      Recusar $juncao
      $item = Get-Item $juncao -Force -ErrorAction SilentlyContinue
      if (-not $item -or -not ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { Erro "a juncao devia ter ficado: $juncao" }
      if (-not (Test-Path $destino)) { Erro "o destino da juncao sumiu: $destino" }
      if ($caso -eq 'cheio' -and -not (Test-Path (Join-Path $destino 'guardar.txt'))) { Erro "sumiu o arquivo do destino: $destino" }
    }

    # Juncao no meio do caminho: a pasta vazia do destino, o destino e o atalho ficam.
    $destino = 'C:\varrebit-destino-meio'
    $juncao = 'C:\varrebit-juncao-meio'
    New-Item -ItemType Directory -Force (Join-Path $destino 'vazia') | Out-Null
    New-Item -ItemType Junction -Path $juncao -Target $destino | Out-Null
    Recusar (Join-Path $juncao 'vazia')
    if (-not (Test-Path (Join-Path $destino 'vazia'))) { Erro 'a pasta do destino sumiu' }
    $item = Get-Item $juncao -Force -ErrorAction SilentlyContinue
    if (-not $item -or -not ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { Erro "a juncao devia ter ficado: $juncao" }
    if (@(ChavesDeProgramas).Count -gt 0) { Erro 'ficou entrada em Programas instalados' }
  }
  'semear' {
    foreach ($d in @($dados) + $doNavegador) {
      New-Item -ItemType Directory -Force (Join-Path $d 'sub') | Out-Null
    }
    Set-Content (Join-Path $dados 'historico.json') '{}'
    Remove-Item (Join-Path $dados 'sub')
    foreach ($d in $doNavegador) { Set-Content (Join-Path $d 'sub\arquivo.txt') 'x' }
  }
  'redirecionar' {
    foreach ($r in $redirecionadas) {
      # As pastas que o ciclo anterior deixou (com administrador o app nao apaga).
      if (Test-Path $r.Link) { Remove-Item -Recurse -Force $r.Link }
      New-Item -ItemType Directory -Force (Join-Path $r.Destino 'sub') | Out-Null
      foreach ($f in $guardados) { Set-Content (Join-Path $r.Destino $f) '{}' }
      New-Item -ItemType Junction -Path $r.Link -Target $r.Destino | Out-Null
    }
  }
  'conferir-redirecionada' {
    foreach ($r in $redirecionadas) {
      foreach ($f in $guardados) {
        if (-not (Test-Path (Join-Path $r.Destino $f))) { Erro "sumiu do destino de $($r.Link): $f" }
      }
      $item = Get-Item $r.Link -Force -ErrorAction SilentlyContinue
      if (-not $item -or -not ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Erro "a juncao devia ter ficado: $($r.Link)"
      } else { [System.IO.Directory]::Delete($r.Link) }
    }
  }
  'instalar' {
    if (-not (Test-Path $Instalador)) { Erro "instalador nao encontrado: $Instalador" }
    elseif ((Test-Path $pasta) -or @(ChavesDeProgramas).Count -gt 0) { Erro 'ja havia uma instalacao antes do teste' }
    else {
      $p = Start-Process -FilePath $Instalador -ArgumentList '/S' -Wait -PassThru
      if ($p.ExitCode -ne 0) { Erro "instalador saiu com codigo $($p.ExitCode)" }
      foreach ($f in @($exe, $ajudante)) {
        if (-not (Test-Path $f)) { Erro "faltou em Program Files: $f" }
      }
      $chaves = @(ChavesDeProgramas)
      if ($chaves.Count -ne 1) { Erro "entrada em Programas instalados: esperava 1, achei $($chaves.Count)" }
      else {
        $p = Get-ItemProperty $chaves[0].PSPath
        Write-Host "Programas instalados: $($chaves[0].Name) versao $($p.DisplayVersion) uninstall $($p.UninstallString)"
        if ($chaves[0].Name -notlike 'HKEY_LOCAL_MACHINE*') { Erro 'a entrada devia estar em HKLM (por maquina)' }
      }
      Write-Host 'Atalhos criados:'; Atalhos | ForEach-Object { Write-Host "  $($_.FullName)" }
    }
  }
  # O app de verdade, sem administrador, e ele mesmo com um arquivo preso.
  'usuario-comum' {
    $nome = 'varteste'
    $senha = ConvertTo-SecureString ('Aa1!' + [guid]::NewGuid().ToString('N')) -AsPlainText -Force
    New-LocalUser -Name $nome -Password $senha | Out-Null
    $perfil = Join-Path $env:SystemDrive "Users\$nome"
    try {
      (ComoUsuario "$env:SystemRoot\System32\cmd.exe" '/c exit').WaitForExit()
      $local = Join-Path $perfil 'AppData\Local'
      $pastas = @((Join-Path $local 'Varrebit'), (Join-Path $local 'com.sthevandev.varrebit'), (Join-Path $perfil 'AppData\Roaming\com.sthevandev.varrebit'))
      $historico = Join-Path $pastas[0] 'historico.json'
      function Semear {
        foreach ($d in $pastas) { New-Item -ItemType Directory -Force $d | Out-Null; Set-Content (Join-Path $d 'historico.json') '{}' }
      }

      Semear
      $aviso = Join-Path $pastas[0] 'aviso.json'
      Copy-Item (Join-Path $dados 'aviso.json') $aviso -Force
      $app = ComoUsuario $exe '--remover-aviso'
      if (-not $app.WaitForExit(60000)) { Erro 'o app nao terminou' }
      elseif ($app.ExitCode -ne 0) { Erro "usuario comum, so o aviso: o app saiu com codigo $($app.ExitCode)" }
      if ((Get-Content $aviso -Raw) -notmatch '"ligado"\s*:\s*false') { Erro 'usuario comum: aviso.json ainda diz que o aviso esta ligado' }

      $app = ComoUsuario $exe '--remover-aviso --apagar-dados'
      if (-not $app.WaitForExit(60000)) { Erro 'o app nao terminou' }
      elseif ($app.ExitCode -ne 0) { Erro "usuario comum: o app saiu com codigo $($app.ExitCode)" }
      foreach ($d in $pastas) { if (Test-Path $d) { Erro "usuario comum: a pasta ficou: $d" } }

      Semear
      $preso = [IO.File]::Open($historico, 'Open', 'Read', 'None')
      try {
        $app = ComoUsuario $exe '--remover-aviso --apagar-dados'
        $sinal = $false
        $limite = (Get-Date).AddSeconds(60)
        while (-not $app.HasExited) {
          if ((Get-Date) -ge $limite) {
            Erro 'arquivo preso: o app nao terminou em 60 s'
            $app.Kill()
            $app.WaitForExit()
            break
          }
          try {
            $m = $null
            if ([Threading.Mutex]::TryOpenExisting('Local\varrebit-dados-ficaram', [ref]$m)) { $sinal = $true; $m.Dispose() }
          } catch [UnauthorizedAccessException] { $sinal = $true }
          Start-Sleep -Milliseconds 200
        }
        if ($app.ExitCode -ne 1) { Erro "arquivo preso: esperava codigo 1, veio $($app.ExitCode)" }
        if (-not $sinal) { Erro 'arquivo preso: o app nao avisou o desinstalador' }
      } finally { $preso.Close() }
    } finally { Remove-LocalUser -Name $nome }
  }
  # Uma segunda conta, sem administrador, liga o proprio aviso com o da
  # primeira ja ligado. A conta fica para 'conferir-contas'.
  'duas-contas' {
    $nome = 'varconta2'
    $texto = 'Aa1!' + [guid]::NewGuid().ToString('N')
    $senha = ConvertTo-SecureString $texto -AsPlainText -Force
    New-LocalUser -Name $nome -Password $senha | Out-Null
    (ComoUsuario "$env:SystemRoot\System32\cmd.exe" '/c exit').WaitForExit()
    $comum = Join-Path $env:ProgramData 'varrebit-duas-contas'
    New-Item -ItemType Directory -Force $comum | Out-Null
    $copia = Join-Path $comum 'teste.exe'
    Copy-Item $Teste $copia -Force
    $p = ComoUsuario $copia 'real_instalacao_liga_o_aviso --include-ignored --nocapture' -Saida
    $erroDele = $p.StandardError.ReadToEndAsync()
    Write-Host $p.StandardOutput.ReadToEnd()
    Write-Host $erroDele.Result
    $p.WaitForExit()
    if ($p.ExitCode -ne 0) { Erro "a segunda conta nao ligou o aviso (codigo $($p.ExitCode))" }
    $tarefas = TarefasDoAviso
    $tarefas | ForEach-Object { Write-Host "tarefa: $($_.TaskName) de $($_.Principal.UserId)" }
    if ($tarefas.Count -ne 2) { Erro "esperava uma tarefa por conta, achei $($tarefas.Count)" }
  }
  # Depois de a primeira conta desinstalar: a tarefa dela saiu, a da outra ficou.
  'conferir-contas' {
    $outra = (Get-LocalUser 'varconta2').SID.Value
    $nomes = @(TarefasDoAviso | ForEach-Object TaskName)
    if (($nomes -join '|') -ne "$tarefa $outra") { Erro "esperava so a tarefa da outra conta, achei: $($nomes -join ', ')" }
    TarefasDoAviso | Unregister-ScheduledTask -Confirm:$false
    Remove-LocalUser 'varconta2'
  }
  'desinstalar' {
    $chaves = @(ChavesDeProgramas)
    if ($chaves.Count -ne 1) { Erro 'sem entrada de desinstalacao'; break }
    $texto = (Get-ItemProperty $chaves[0].PSPath).UninstallString
    $un = $texto.Trim('"')
    if (-not (Test-Path $un)) { Erro "desinstalador nao existe: $un"; break }
    $parametros = @(if ($Janela) { '/P' } else { '/S' })
    if ($ApagarDados) { $parametros += '/DELETEAPPDATA' }
    if ($ComAppAberto) {
      $app = Start-Process -FilePath $exe -PassThru
      Start-Sleep -Seconds 20
      if ($app.HasExited) { Erro "o app nao ficou aberto (codigo $($app.ExitCode))"; break }
      $webview = Join-Path $env:LOCALAPPDATA 'com.sthevandev.varrebit\EBWebView'
      if (-not (Test-Path $webview)) { Erro 'o navegador embutido nao abriu' ; break }
    }
    if ($SemApp) { Remove-Item $exe }
    if ($ComoSistema) {
      $acao = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\cmd.exe" -Argument '/c exit 0'
      foreach ($n in 1001, 1002) {
        Register-ScheduledTask -TaskPath '\' -TaskName "$tarefa S-1-5-21-1-2-3-$n" -Action $acao | Out-Null
      }
      $acao = New-ScheduledTaskAction -Execute $un -Argument ($parametros -join ' ')
      Register-ScheduledTask -TaskName 'varrebit-desinstalar' -Action $acao -User 'SYSTEM' -RunLevel Highest | Out-Null
      Start-ScheduledTask -TaskName 'varrebit-desinstalar'
    } elseif ($Janela) {
      Start-Process -FilePath $un -ArgumentList $parametros
      $limite = (Get-Date).AddMinutes(3)
      do { Start-Sleep -Milliseconds 500; $texto = [Aviso]::Fechar('podem ter ficado') } while (-not $texto -and (Get-Date) -lt $limite)
      if ($texto) { Write-Host "aviso na tela:`n$texto" } else { Erro 'o aviso de dados que ficaram nao apareceu' }
    } else {
      $p = Start-Process -FilePath $un -ArgumentList $parametros -Wait -PassThru
      Write-Host "desinstalador saiu com codigo $($p.ExitCode)"
    }
    # O desinstalador do NSIS passa o trabalho a uma copia temporaria e volta antes
    # de terminar: espera a pasta sumir (ate 2 minutos).
    $limite = (Get-Date).AddMinutes(2)
    while ((Test-Path $pasta) -and (Get-Date) -lt $limite) { Start-Sleep -Seconds 2 }
    Start-Sleep -Seconds 3
    if ($ComoSistema) {
      Unregister-ScheduledTask -TaskName 'varrebit-desinstalar' -Confirm:$false
      if (Test-Path $pasta) { Erro 'como SYSTEM: a pasta do programa ficou' }
      $sobrou = @(TarefasDoAviso | ForEach-Object TaskName)
      if ($sobrou.Count -ne 0) { Erro "como SYSTEM: ficaram tarefas de aviso: $($sobrou -join ', ')" }
    }
  }
  'restos' {
    if (Test-Path $pasta) { Erro "a pasta de Program Files ficou: $(Get-ChildItem $pasta -Force | ForEach-Object Name)" }
    foreach ($c in ChavesDeProgramas) { Erro "entrada em Programas instalados ficou: $($c.Name)" }
    foreach ($a in Atalhos) { Erro "atalho ficou: $($a.FullName)" }
    if (TarefaExiste) { Erro "a tarefa '$tarefa' ficou" }
    foreach ($k in ChavesDoAviso) { Erro "chave do aviso ficou: $k" }
    Get-Process -Name 'varrebit*' -ErrorAction SilentlyContinue | ForEach-Object { Erro "processo ficou: $($_.Name)" }
    $chaveInst = @(ChaveDoInstalador)
    if ($SemApp -or $ApagarDados) {
      # Sem o app, ou com o app recusando rodar com administrador: os dados ficam.
      foreach ($d in @($dados) + $doNavegador) {
        if (-not (Test-Path $d)) { Erro "a pasta devia ter ficado: $d" }
      }
      foreach ($k in $chaveInst) { Erro "chave do instalador ficou mesmo com /DELETEAPPDATA: $k" }
      # A copia do desinstalador ja terminou: nenhuma mensagem segurou o modo silencioso.
      Get-Process -Name 'Un_*', 'Au_*' -ErrorAction SilentlyContinue | ForEach-Object { Erro "desinstalador ainda aberto: $($_.Name)" }
    } else {
      Write-Host 'Fica de proposito (sem /DELETEAPPDATA):'
      if (Test-Path $dados) {
        Write-Host "  $dados : $((Get-ChildItem $dados -Force | ForEach-Object Name) -join ', ')"
        $aviso = Join-Path $dados 'aviso.json'
        if (Test-Path $aviso) {
          # A CI roda como administrador: o app nao grava nada, o arquivo fica como estava.
          # O caso comum, que desliga o aviso, e conferido em usuario-comum.
          if ((Get-Content $aviso -Raw) -notmatch '"ligado"\s*:\s*true') { Erro 'aviso.json mudou com administrador' }
        } else { Erro 'aviso.json devia existir (o aviso foi ligado pelo teste)' }
      } else { Erro "esperava a pasta de dados em $dados (historico e aviso.json)" }
      foreach ($k in $chaveInst) { Write-Host "  chave do instalador: $k" }
      foreach ($d in $doNavegador) {
        if (Test-Path $d) { Write-Host "  $d" }
      }
    }
  }
}

if ($erros.Count -gt 0) { Write-Host "$($erros.Count) problema(s)."; exit 1 }
Write-Host "OK: $Passo"
# O ultimo "schtasks /Query" de proposito sai com 1 (a tarefa nao existe mais): nao deixa isso virar o codigo do passo.
exit 0
