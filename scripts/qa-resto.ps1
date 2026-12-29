if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { exit 2 }
$p = @(Get-Process -Name 'varrebit*' -ErrorAction SilentlyContinue)
Write-Host "RESTO processos=$($p.Count) $(($p | ForEach-Object Name) -join ',')"
Write-Host "RESTO usuario=$([bool](Get-LocalUser varteste -ErrorAction SilentlyContinue))"
$h = 'C:\Users\varteste\AppData\Local\Varrebit\historico.json'
if (Test-Path $h) { try { [IO.File]::Open($h, 'Open', 'ReadWrite', 'None').Close(); Write-Host 'RESTO arquivo=livre' } catch { Write-Host "RESTO arquivo=preso $_" } } else { Write-Host 'RESTO arquivo=ausente' }
exit 0
