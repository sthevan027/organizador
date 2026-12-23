# Historico no app instalado: zero, uma limpeza de verdade e mais de 20. So na CI.
param([Parameter(Mandatory)][string]$Instalador, [string]$Caso = 'historico')
. (Join-Path $PSScriptRoot 'comum.ps1')

$env:QA_SAIDA = $Saida
$script:Falhas = 0
function Fechar {
  Get-Process -Name $N.Binario, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep 5
}
# Abre o app instalado na sessao do usuario comum, com a porta de depuracao do WebView2.
function Rodar([string]$cenario, [int]$qtd = 0) {
  Fechar
  NaSessao comum "`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; Start-Process `$N.Exe -Wait" -SemEsperar | Out-Null
  & bun (Join-Path $PSScriptRoot 'historico.mjs') $cenario $qtd 2>&1 | Tee-Object -FilePath "$Saida\historico.log" -Append | Out-Host
  if ($LASTEXITCODE) { $script:Falhas++ }
  Fechar
}
function GravarHistorico([int]$qtd) {
  New-Item -ItemType Directory -Force $PastaHist | Out-Null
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
  ConvertTo-Json @($lista) -Depth 6 -Compress | Set-Content "$PastaHist\historico.json"
  & icacls.exe $PastaHist /grant '*S-1-5-32-545:(OI)(CI)M' /T | Out-Null
}

Preparar $Instalador
NovoUsuario comum; AbrirSessao comum
# No commit testado o historico fica no D: quando ele existe.
$PastaHist = if (Test-Path 'D:\') { "D:\$($N.PastaDados)" } else { "$($U.comum.Perfil)\AppData\Local\$($N.PastaDados)" }
Nota "instalador $((Get-FileHash $Instalador).Hash); historico em $PastaHist; existe antes: $(Test-Path "$PastaHist\historico.json")"

Rodar zero

# Pasta de teste: arquivos velhos no temporario do usuario, e um novo que tem de ficar.
NaSessao comum @'
$d = Join-Path $env:LOCALAPPDATA 'Temp\qa-velho'; New-Item -ItemType Directory -Force $d | Out-Null
1..3 | ForEach-Object { $f = Join-Path $d "velho$_.tmp"; [IO.File]::WriteAllBytes($f, [byte[]]::new(1MB)); $i = Get-Item $f; $i.CreationTime = $i.LastWriteTime = $i.LastAccessTime = (Get-Date).AddDays(-30) }
Set-Content (Join-Path $d 'novo.tmp') 'fica'
'semeado'
'@ | Out-Null
$teste = "$($U.comum.Perfil)\AppData\Local\Temp\qa-velho"
Rodar limpeza
$velhos = @(Get-ChildItem $teste -Filter 'velho*' -ErrorAction SilentlyContinue).Count
Conferir 'limpeza de verdade' '3 velhos apagados, novo fica' ($velhos -eq 0 -and (Test-Path "$teste\novo.tmp")) "velhos=$velhos novo=$(Test-Path "$teste\novo.tmp")"
Conferir 'historico gravado pelo app' 'arquivo existe' (Test-Path "$PastaHist\historico.json") "$PastaHist"
if (Test-Path "$PastaHist\historico.json") { Copy-Item "$PastaHist\historico.json" "$Saida\historico-da-limpeza.json" }
Rodar reaberto

foreach ($qtd in 20, 21, 45) { GravarHistorico $qtd; Rodar muitas $qtd }

$script:Linhas | Export-Csv "$Saida\historico.csv" -NoTypeInformation
$ruins = @($script:Linhas | Where-Object { -not $_.ok }).Count + $script:Falhas
Write-Host "FIM | cenarios ou itens com falha: $ruins"
if ($ruins) { exit 1 }
