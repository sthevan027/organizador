<#
  Abre uma sessao com area de trabalho de um usuario de teste, por conexao remota
  para a propria maquina. So roda na CI (maquina descartavel).
#>
param([Parameter(Mandatory)][string]$Usuario, [Parameter(Mandatory)][string]$Senha)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { Write-Host 'Recusado: so roda na CI.'; exit 2 }

$ts = 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server'
Set-ItemProperty $ts fDenyTSConnections 0
Set-ItemProperty "$ts\WinStations\RDP-Tcp" UserAuthentication 0
Start-Service TermService
Add-LocalGroupMember -Group 'Remote Desktop Users' -Member $Usuario -ErrorAction SilentlyContinue

$cliente = 'HKCU:\Software\Microsoft\Terminal Server Client'
New-Item -Force $cliente | Out-Null
Set-ItemProperty $cliente AuthenticationLevelOverride 0 -Type DWord
& cmdkey.exe /generic:TERMSRV/127.0.0.2 /user:"$env:COMPUTERNAME\$Usuario" /pass:$Senha | Out-Null
$p = Start-Process mstsc.exe -ArgumentList '/v:127.0.0.2', '/w:1280', '/h:800' -PassThru

$limite = (Get-Date).AddMinutes(3)
do {
  Start-Sleep -Seconds 3
  $sessao = Get-Process explorer -IncludeUserName -ErrorAction SilentlyContinue |
    Where-Object { $_.UserName -like "*\$Usuario" } | Select-Object -First 1
} while (-not $sessao -and (Get-Date) -lt $limite)
if (-not $sessao) {
  Write-Host "sem area de trabalho para $Usuario (mstsc vivo: $(-not $p.HasExited))"
  & query.exe session
  exit 1
}
Write-Host "sessao $($sessao.SessionId) aberta para $Usuario"
"SESSAO=$($sessao.SessionId)" >> $env:GITHUB_ENV
