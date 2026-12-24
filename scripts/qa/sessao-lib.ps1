# Carregado dentro da sessao de um usuario de teste: janelas e captura de tela.
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Win {
  delegate bool Volta(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Volta f, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr pai, Volta f, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h);
  [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr h);
  static string Texto(IntPtr h) { var s = new StringBuilder(4096); GetWindowText(h, s, s.Capacity); return s.ToString(); }
  // "janela|filha|classe|texto" de tudo que esta visivel.
  public static string[] Controles() {
    var l = new List<string>();
    EnumWindows((j, a) => {
      if (IsWindowVisible(j)) EnumChildWindows(j, (f, b) => {
        if (IsWindowVisible(f) && IsWindowEnabled(f)) {
          var c = new StringBuilder(256); GetClassName(f, c, 256);
          l.Add(j.ToInt64() + "|" + f.ToInt64() + "|" + c + "|" + Texto(f).Replace("|", "/").Replace("\r", " ").Replace("\n", " "));
        }
        return true;
      }, IntPtr.Zero);
      return true;
    }, IntPtr.Zero);
    return l.ToArray();
  }
}
'@
function Controles {
  [Win]::Controles() | ForEach-Object {
    $p = $_.Split('|')
    [pscustomobject]@{ Janela = [IntPtr][long]$p[0]; Alca = [IntPtr][long]$p[1]; Classe = $p[2]; Texto = $p[3] }
  }
}
function Foto([string]$arquivo) {
  try {
    $r = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = New-Object System.Drawing.Bitmap $r.Width, $r.Height
    $g = [System.Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($r.Location, [System.Drawing.Point]::Empty, $r.Size)
    $b.Save("C:\Users\Public\qa\$arquivo.png")
    "captura: $arquivo"
  } catch { "captura falhou: $_" }
}
function Apertar($c) { [void][Win]::PostMessage($c.Alca, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) }  # BM_CLICK

# Faz o caminho da pessoa: abre o desinstalador, marca (ou nao) a caixa, confirma,
# e anota a mensagem se ela aparecer.
# O NSIS se copia para uma pasta temporaria (~nsu*) e roda de la: o nome do processo varia.
function ProcessosDoDesinstalador {
  Get-Process | Where-Object { $_.Name -match '^(Un|Au)(_.*)?$|^uninstall$' -or $_.Path -like '*\~nsu*' }
}
function DesinstalarPelaTela([bool]$apagar, [string]$rotulo) {
  Start-Process $N.Desinstalador
  $inicio = $null; $confirmou = $false; $ausente = 0; $vistos = @{}; $dialogos = @{}
  $limite = (Get-Date).AddMinutes(4)
  while ((Get-Date) -lt $limite) {
    Start-Sleep -Milliseconds 700
    $c = @(Controles)
    $msg = $c | Where-Object { $_.Texto -like '*podem ter ficado*' } | Select-Object -First 1
    if ($msg) {
      "MENSAGEM apos $([int]((Get-Date) - $inicio).TotalSeconds) s: $($msg.Texto)"
      Start-Sleep 1; [void][Win]::SetForegroundWindow($msg.Janela); Start-Sleep 1
      Foto "$rotulo-mensagem"
      # Numa caixa so com OK o botao nao tem o numero 1: aperta o proprio botao.
      $c | Where-Object { $_.Classe -eq 'Button' -and $_.Janela -eq $msg.Janela -and ($_.Texto -replace '&', '') -eq 'OK' } | ForEach-Object { Apertar $_ }
      Start-Sleep 2; $c = @(Controles)
    }
    if (-not $confirmou) {
      $botao = $c | Where-Object { $_.Classe -eq 'Button' -and ($_.Texto -replace '&', '') -match '^Desinstalar$' } | Select-Object -First 1
      if ($botao) {
        $caixa = $c | Where-Object { $_.Classe -eq 'Button' -and $_.Janela -eq $botao.Janela -and ($_.Texto -replace '&', '') -match 'dados|data' } | Select-Object -First 1
        if ($caixa) { "caixa: $($caixa.Texto)"; if ($apagar) { Apertar $caixa; Start-Sleep 1; "caixa marcada: $([Win]::SendMessage($caixa.Alca, 0x00F0, [IntPtr]::Zero, [IntPtr]::Zero))" } }
        else { "ERRO: nao achei a caixa de apagar dados: $(($c | Where-Object Janela -eq $botao.Janela | ForEach-Object Texto) -join ' / ')" }
        Foto "$rotulo-antes"
        Apertar $botao; $confirmou = $true; $inicio = Get-Date
      }
      continue
    }
    # Outra caixa do desinstalador (ex.: app ainda aberto): anota o texto e confirma.
    foreach ($d in @($c | Where-Object { $_.Classe -eq 'Static' -and $_.Texto -match 'execu|aberto|running' })) {
      if (-not $dialogos[$d.Texto]) {
        $dialogos[$d.Texto] = 1; "DIALOGO apos $([int]((Get-Date) - $inicio).TotalSeconds) s: $($d.Texto)"; Foto "$rotulo-dialogo"
        [void][Win]::PostMessage($d.Janela, 0x0111, [IntPtr]1, [IntPtr]::Zero)
      }
    }
    $fechar = $c | Where-Object { $_.Classe -eq 'Button' -and ($_.Texto -replace '&', '') -match '^(Fechar|Concluir|Terminar)$' } | Select-Object -First 1
    if ($fechar) { "fim apos $([int]((Get-Date) - $inicio).TotalSeconds) s"; Foto "$rotulo-fim"; Apertar $fechar; return }
    $vivos = @(ProcessosDoDesinstalador)
    $vivos | ForEach-Object { $vistos[$_.Name] = 1 }
    if ($vivos.Count) { $ausente = 0 } else { $ausente++ }
    # Sem processo varias vezes seguidas e a pasta ja removida (ou 60 s): acabou.
    if ($ausente -ge 8 -and (-not (Test-Path $N.Pasta) -or ((Get-Date) - $inicio).TotalSeconds -gt 60)) {
      "processos do desinstalador vistos: $($vistos.Keys -join ',')"
      "fim (janela saiu) apos $([int]((Get-Date) - $inicio).TotalSeconds) s"; return
    }
  }
  Foto "$rotulo-travou"
  "ERRO: desinstalador nao terminou; textos: $((Controles | ForEach-Object Texto | Where-Object { $_ }) -join ' / ')"
}
