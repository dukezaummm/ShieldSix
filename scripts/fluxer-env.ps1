# Webhook dos relatorios (crash automatico e botao de feedback) so na build.
# Le %USERPROFILE%\.shieldsix-keys\fluxer-webhook.txt e poe em SHIELDSIX_FLUXER_WEBHOOK, que o
# compilador embute no exe (option_env! em src-tauri\src\report.rs). Sem o arquivo, os relatorios
# ficam desligados em silencio. O endereco nunca e impresso nem gravado em log.
# Uso (dot-source): . "$PSScriptRoot\fluxer-env.ps1"; Enable-FluxerEnv; ...; Disable-FluxerEnv

function Enable-FluxerEnv {
  $file = Join-Path $env:USERPROFILE ".shieldsix-keys\fluxer-webhook.txt"
  $url = $null
  if (Test-Path -LiteralPath $file) {
    $url = ((Get-Content -LiteralPath $file -Raw -ErrorAction SilentlyContinue) -as [string])
    if ($url) { $url = $url.Trim() }
  }
  if ($url -and $url -match '^https://[^/\s@]+\.[^/\s@]+/.*webhooks/[A-Za-z0-9]+/[A-Za-z0-9_-]{8,}') {
    $env:SHIELDSIX_FLUXER_WEBHOOK = $url
    Write-Host "Relatorios: ligados nesta build."
  } else {
    Remove-Item Env:SHIELDSIX_FLUXER_WEBHOOK -ErrorAction SilentlyContinue
    Write-Host "Relatorios: desligados nesta build (sem webhook)."
  }
}

function Disable-FluxerEnv {
  Remove-Item Env:SHIELDSIX_FLUXER_WEBHOOK -ErrorAction SilentlyContinue
}
