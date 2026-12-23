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
function DesinstalarPelaTela([bool]$apagar, [string]$rotulo) {
  Start-Process $N.Desinstalador
  $inicio = $null; $confirmou = $false
  $limite = (Get-Date).AddMinutes(4)
  while ((Get-Date) -lt $limite) {
    Start-Sleep -Milliseconds 700
    $c = @(Controles)
    $msg = $c | Where-Object { $_.Texto -like '*podem ter ficado*' } | Select-Object -First 1
    if ($msg) {
      "MENSAGEM apos $([int]((Get-Date) - $inicio).TotalSeconds) s: $($msg.Texto)"
      Start-Sleep 1; [void][Win]::SetForegroundWindow($msg.Janela); Start-Sleep 1
      Foto "$rotulo-mensagem"
      [void][Win]::PostMessage($msg.Janela, 0x0111, [IntPtr]1, [IntPtr]::Zero)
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
    $fechar = $c | Where-Object { $_.Classe -eq 'Button' -and ($_.Texto -replace '&', '') -match '^(Fechar|Concluir|Terminar)$' } | Select-Object -First 1
    if ($fechar) { "fim apos $([int]((Get-Date) - $inicio).TotalSeconds) s"; Foto "$rotulo-fim"; Apertar $fechar; return }
    if (-not (Get-Process -Name 'Un_*', 'Au_*', 'uninstall' -ErrorAction SilentlyContinue)) { "fim (janela saiu) apos $([int]((Get-Date) - $inicio).TotalSeconds) s"; return }
  }
  Foto "$rotulo-travou"
  "ERRO: desinstalador nao terminou; textos: $((Controles | ForEach-Object Texto | Where-Object { $_ }) -join ' / ')"
}
