param([Parameter(Mandatory)][string]$Instalador)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { exit 2 }
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Jan {
  delegate bool V(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(V f, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, V f, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public class C { public IntPtr Janela; public IntPtr H; public string Classe; public string Texto; public bool Ativo; }
  public static List<C> Ler(uint alvo) {
    var r = new List<C>();
    EnumWindows((w, a) => {
      uint pid; GetWindowThreadProcessId(w, out pid);
      if (pid != alvo || !IsWindowVisible(w)) return true;
      EnumChildWindows(w, (f, b) => {
        if (!IsWindowVisible(f)) return true;
        var t = new StringBuilder(2048); GetWindowText(f, t, 2048);
        var k = new StringBuilder(128); GetClassName(f, k, 128);
        r.Add(new C { Janela = w, H = f, Classe = k.ToString(), Texto = t.ToString(), Ativo = IsWindowEnabled(f) });
        return true;
      }, IntPtr.Zero);
      return true;
    }, IntPtr.Zero);
    return r;
  }
}
'@
foreach ($modo in 'janela', 'passivo') {
  foreach ($caso in 'nova', 'cheia') {
    $d = "C:\qa-$modo-$caso"
    if ($caso -eq 'cheia') { New-Item -ItemType Directory -Force $d | Out-Null; Set-Content "$d\guardar.txt" 'guardar' }
    $a = @(); if ($modo -eq 'passivo') { $a += '/P' }; $a += "/D=$d"
    $p = Start-Process $Instalador -ArgumentList $a -PassThru; $null = $p.Handle
    $limite = (Get-Date).AddSeconds(90); $viu = $false
    while (-not $p.HasExited -and (Get-Date) -lt $limite) {
      Start-Sleep -Seconds 2
      $c = [Jan]::Ler([uint32]$p.Id)
      $msg = $c | Where-Object { $_.Classe -eq 'Static' -and $_.Texto -match 'dentro de Program Files' } | Select-Object -First 1
      $botoes = @($c | Where-Object { $_.Classe -eq 'Button' -and $_.Ativo })
      if ($msg) {
        if (-not $viu) { Write-Host "  mensagem na tela: $($msg.Texto)" }; $viu = $true
        $b = $botoes | Where-Object { $_.Janela -eq $msg.Janela } | Select-Object -First 1
      } else {
        $re = if ($viu) { '^(Fechar|Cancelar|Terminar|Concluir|Sair)' } else { '^(Avançar|Próximo|Instalar|Seguinte)' }
        $b = $botoes | Where-Object { $_.Texto.Replace('&', '') -match $re } | Select-Object -First 1
      }
      Write-Host "  botoes: $(($botoes | ForEach-Object Texto) -join ' | ') -> $($b.Texto)"
      if ($b) { [void][Jan]::PostMessage($b.H, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) }
    }
    $fim = $p.HasExited; if (-not $fim) { $p.Kill(); $p.WaitForExit() }
    Write-Host "RESULTADO $modo $caso : terminou=$fim codigo=$($p.ExitCode) mensagem=$viu pasta=$(Test-Path $d) arquivo=$(Test-Path "$d\guardar.txt") app=$(Test-Path "$d\varrebit.exe")"
  }
}
exit 0
