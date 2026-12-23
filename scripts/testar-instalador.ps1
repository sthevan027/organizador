<#
  Passos do teste de instalar e desinstalar. SO RODA NA CI (maquina descartavel do
  GitHub, ja com administrador): instala de verdade em Program Files, mexe no
  Agendador e no Registro. Em qualquer outro computador ele se recusa a rodar.

  Uso (pela CI):
    testar-instalador.ps1 -Passo instalar -Instalador <setup.exe>
    testar-instalador.ps1 -Passo semear
    testar-instalador.ps1 -Passo desinstalar [-ApagarDados] [-ComAppAberto] [-SemApp]
    testar-instalador.ps1 -Passo restos [-ApagarDados] [-SemApp]
    testar-instalador.ps1 -Passo recusa -Instalador <setup.exe>
    testar-instalador.ps1 -Passo redirecionar
    testar-instalador.ps1 -Passo conferir-redirecionada
#>
param(
  [Parameter(Mandatory)][ValidateSet('instalar', 'desinstalar', 'restos', 'recusa', 'redirecionar', 'conferir-redirecionada', 'semear')][string]$Passo,
  [string]$Instalador,
  [switch]$ApagarDados,
  [switch]$ComAppAberto,
  # O app nao pode ser aberto na desinstalacao: os dados pedidos ficam.
  [switch]$SemApp
)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) {
  Write-Host 'Recusado: este teste instala e desinstala de verdade e so roda na CI.'
  exit 2
}

$pasta = Join-Path $env:ProgramFiles 'Organizador'
$exe = Join-Path $pasta 'organizador.exe'
$ajudante = Join-Path $pasta 'organizador-ajudante.exe'
$tarefa = 'Organizador - Aviso semanal'
$dados = Join-Path $env:LOCALAPPDATA 'Organizador'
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
        if ($p.DisplayName -eq 'Organizador') { $_ }
      }
    }
  }
}

function Atalhos {
  $pastas = @('CommonPrograms', 'Programs', 'CommonDesktopDirectory', 'Desktop') |
    ForEach-Object { [Environment]::GetFolderPath($_) } | Where-Object { $_ -and (Test-Path $_) }
  foreach ($p in $pastas) {
    Get-ChildItem $p -Filter 'Organizador*.lnk' -Recurse -ErrorAction SilentlyContinue
  }
}

function TarefaExiste {
  & schtasks.exe /Query /TN $tarefa *> $null
  return ($LASTEXITCODE -eq 0)
}

function ChavesDoAviso {
  foreach ($k in @(
      'HKCU:\Software\Classes\organizador-aviso',
      'HKCU:\Software\Classes\AppUserModelId\com.sthevandev.organizador')) {
    if (Test-Path $k) { $k }
  }
}

function ChaveDoInstalador {
  foreach ($base in @('HKLM:\SOFTWARE', 'HKLM:\SOFTWARE\WOW6432Node', 'HKCU:\SOFTWARE')) {
    Get-ChildItem $base -ErrorAction SilentlyContinue | ForEach-Object {
      $sub = Join-Path $_.PSPath 'Organizador'
      if (Test-Path $sub) { $sub }
    }
  }
}

Add-Type -Namespace Teste -Name Janela -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetShellWindow();'
$temAreaDeTrabalho = [Teste.Janela]::GetShellWindow() -ne [IntPtr]::Zero
Write-Host "area de trabalho aberta: $temAreaDeTrabalho"

$doNavegador = @("$env:APPDATA\com.sthevandev.organizador", "$env:LOCALAPPDATA\com.sthevandev.organizador")
# Pasta redirecionada -> para onde ela aponta.
$n = 0
$redirecionadas = foreach ($link in @($dados) + $doNavegador) {
  $n++
  @{ Link = $link; Destino = Join-Path $env:RUNNER_TEMP "destino-$n" }
}
$guardados = @('aviso.json', 'historico.json', 'outro.txt', 'sub\outro.txt')

switch ($Passo) {
  'recusa' {
    $fora = 'C:\organizador-fora'
    $p = Start-Process -FilePath $Instalador -ArgumentList '/S', "/D=$fora" -Wait -PassThru
    Write-Host "instalador saiu com codigo $($p.ExitCode)"
    if ($p.ExitCode -eq 0) { Erro 'o instalador aceitou uma pasta fora de Program Files' }
    if (Test-Path (Join-Path $fora 'organizador.exe')) { Erro 'arquivos foram copiados para fora de Program Files' }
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
      if (Test-Path $r.Link) { Erro "a pasta ja existia: $($r.Link)"; continue }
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
  'desinstalar' {
    $chaves = @(ChavesDeProgramas)
    if ($chaves.Count -ne 1) { Erro 'sem entrada de desinstalacao'; break }
    $texto = (Get-ItemProperty $chaves[0].PSPath).UninstallString
    $un = $texto.Trim('"')
    if (-not (Test-Path $un)) { Erro "desinstalador nao existe: $un"; break }
    $parametros = @('/S')
    if ($ApagarDados) { $parametros += '/DELETEAPPDATA' }
    if ($ComAppAberto) {
      $app = Start-Process -FilePath $exe -PassThru
      Start-Sleep -Seconds 20
      if ($app.HasExited) { Erro "o app nao ficou aberto (codigo $($app.ExitCode))"; break }
      $webview = Join-Path $env:LOCALAPPDATA 'com.sthevandev.organizador\EBWebView'
      if (-not (Test-Path $webview)) { Erro 'o navegador embutido nao abriu' ; break }
    }
    if ($SemApp) { Remove-Item $exe }
    $p = Start-Process -FilePath $un -ArgumentList $parametros -Wait -PassThru
    Write-Host "desinstalador saiu com codigo $($p.ExitCode)"
    # O desinstalador do NSIS passa o trabalho a uma copia temporaria e volta antes
    # de terminar: espera a pasta sumir (ate 2 minutos).
    $limite = (Get-Date).AddMinutes(2)
    while ((Test-Path $pasta) -and (Get-Date) -lt $limite) { Start-Sleep -Seconds 2 }
    Start-Sleep -Seconds 3
  }
  'restos' {
    if (Test-Path $pasta) { Erro "a pasta de Program Files ficou: $(Get-ChildItem $pasta -Force | ForEach-Object Name)" }
    foreach ($c in ChavesDeProgramas) { Erro "entrada em Programas instalados ficou: $($c.Name)" }
    foreach ($a in Atalhos) { Erro "atalho ficou: $($a.FullName)" }
    if (TarefaExiste) { Erro "a tarefa '$tarefa' ficou" }
    foreach ($k in ChavesDoAviso) { Erro "chave do aviso ficou: $k" }
    Get-Process -Name 'organizador*' -ErrorAction SilentlyContinue | ForEach-Object { Erro "processo ficou: $($_.Name)" }
    $chaveInst = @(ChaveDoInstalador)
    if ($SemApp) {
      foreach ($d in @($dados) + $doNavegador) {
        if (-not (Test-Path $d)) { Erro "sem o app, a pasta devia ter ficado: $d" }
      }
      foreach ($k in $chaveInst) { Erro "chave do instalador ficou mesmo com /DELETEAPPDATA: $k" }
      # A copia do desinstalador ja terminou: nenhuma mensagem segurou o modo silencioso.
      Get-Process -Name 'Un_*', 'Au_*' -ErrorAction SilentlyContinue | ForEach-Object { Erro "desinstalador ainda aberto: $($_.Name)" }
    } elseif ($ApagarDados) {
      if (Test-Path $dados) { Erro "pasta de dados ficou mesmo com /DELETEAPPDATA: $dados" }
      foreach ($k in $chaveInst) { Erro "chave do instalador ficou mesmo com /DELETEAPPDATA: $k" }
      foreach ($d in $doNavegador) {
        if (Test-Path $d) { Erro "pasta do identificador ficou mesmo com /DELETEAPPDATA: $d" }
      }
    } else {
      Write-Host 'Fica de proposito (sem /DELETEAPPDATA):'
      if (Test-Path $dados) {
        Write-Host "  $dados : $((Get-ChildItem $dados -Force | ForEach-Object Name) -join ', ')"
        $aviso = Join-Path $dados 'aviso.json'
        if (Test-Path $aviso) {
          if ((Get-Content $aviso -Raw) -notmatch '"ligado"\s*:\s*false') {
            # Sem area de trabalho o app nao pode rodar como usuario comum: a tarefa
            # e as chaves saem mesmo assim (conferido acima), o arquivo fica como estava.
            if ($temAreaDeTrabalho) { Erro 'aviso.json ainda diz que o aviso esta ligado' }
            else { Write-Host '  aviso.json continua "ligado" (sem area de trabalho)' }
          }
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
