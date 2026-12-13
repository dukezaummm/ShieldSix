# Build diaria do launcher (so o exe, sem instalador), sem caminhos da maquina dentro do binario.
# Uso: .\scripts\build-dev.ps1   (o jogo precisa estar fechado)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (Get-Process larp -ErrorAction SilentlyContinue) { throw "O LARP esta aberto: feche o jogo antes de compilar." }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
$sep = [char]0x1f
$env:CARGO_ENCODED_RUSTFLAGS = @(
  "--remap-path-prefix=$cargoHome=/cargo",
  "--remap-path-prefix=$rustupHome=/rustup",
  "--remap-path-prefix=$root=/src"
) -join $sep
# webhook dos relatorios so no ambiente desta build (nunca no git nem no log)
. (Join-Path $PSScriptRoot "fluxer-env.ps1")
Enable-FluxerEnv
Push-Location $root
try {
  # o tauri escreve "Info ..." no stderr: com Stop o PowerShell 5.1 trata isso como erro
  $ErrorActionPreference = 'Continue'
  & npx tauri build --no-bundle
  if ($LASTEXITCODE -ne 0) { throw "tauri build falhou (codigo $LASTEXITCODE)." }
} finally {
  Disable-FluxerEnv
  Pop-Location
}
