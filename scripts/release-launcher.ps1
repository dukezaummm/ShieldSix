<#
.SYNOPSIS
  Gera o instalador assinado do ShieldSix e o latest.json da atualizacao automatica do launcher.

.DESCRIPTION
  1. Le a versao de src-tauri\tauri.conf.json.
  1b. Empacota o kit DUKE-LARP-XESS (scripts\bundle-kit.ps1: export de uma copia, trava de limpeza,
     resources\kit\duke-kit-<versao>.zip + .sha256): o instalador leva o kit dentro. -ReuseKit usa o
     zip que ja esta la (passa de novo pela trava); -NoKit gera sem o kit.
  1c. Confere o payload da build (resources\larp: payload.zip e MANIFEST.json) contra SHA256SUMS.
  2. Roda `npx tauri build` com createUpdaterArtifacts ligado (so nesta build), assinando com a
     chave privada que esta na variavel de ambiente TAURI_SIGNING_PRIVATE_KEY (conteudo ou caminho
     do arquivo) e, se houver, TAURI_SIGNING_PRIVATE_KEY_PASSWORD. A chave nunca e gravada.
     Com -Local a build sai com createUpdaterArtifacts desligado (--config): sem chave, sem .sig.
  3. Escreve src-tauri\target\release\bundle\nsis\latest.json com a assinatura do .sig e o
     <instalador>.sha256 (formato do sha256sum).
  3b. Gera a copia portatil ShieldSix_<versao>_x64-portatil.zip (+ .sha256) em bundle\nsis: shieldsix.exe,
     resources\kit e resources\larp (os mesmos arquivos que o instalador leva, tauri.conf.json
     bundle.resources) e portatil.txt (scripts\portatil.txt), o marcador que o launcher le
     (launcher::is_portable: atualiza pela pagina da release, sem instalador). O latest.json nao muda.
  4. Com -Upload, cria a release vX.Y.Z como RASCUNHO (gh), sobe instalador, .sig, .sha256,
     latest.json, o zip portatil e o .sha256 dele, release\mods.json e os zips do catalogo que apontam para esta tag, e so no fim
     libera a release como Latest (sem janela em que latest.json/mods.json dao 404).
     Notas (-Notes/-NotesFile) sao obrigatorias fora do -Local.

  Passo a passo: rodar com -Repo dono/repositorio e a chave em TAURI_SIGNING_PRIVATE_KEY (fora do repositorio).

.EXAMPLE
  $env:TAURI_SIGNING_PRIVATE_KEY = "$env:USERPROFILE\.tauri\shieldsix.key"
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<senha>"
  .\scripts\release-launcher.ps1 -Repo dono/shieldsix -NotesFile .\notas-0.5.0.md -Upload

.EXAMPLE
  # instalador local para testar: sem chave, sem atualizador, sem GitHub (nada e publicado)
  .\scripts\release-launcher.ps1 -Local
#>
[CmdletBinding()]
param(
  # dono/repositorio no GitHub (o mesmo do endpoint em tauri.conf.json)
  [string]$Repo = "",
  # Novidades da versao (texto). Use -Notes ou -NotesFile.
  [string]$Notes = "",
  [string]$NotesFile = "",
  # Pula o build e so refaz o latest.json com o que ja esta em bundle\nsis
  [switch]$SkipBuild,
  # Sobe os arquivos para a release no GitHub (precisa do gh logado)
  [switch]$Upload,
  # Instalador local: sem assinatura, sem latest.json, sem -Repo, sem upload
  [switch]$Local,
  # Usa o resources\kit\duke-kit-*.zip que ja existe (so repassa pela trava de limpeza)
  [switch]$ReuseKit,
  # Gera o instalador sem o kit
  [switch]$NoKit,
  # Pasta do kit para o bundle-kit.ps1 (padrao: ..\Larp\DUKE-LARP-XESS)
  [string]$KitDir = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$conf = Join-Path $root "src-tauri\tauri.conf.json"
$cfg = Get-Content $conf -Raw -Encoding UTF8 | ConvertFrom-Json
$version = $cfg.version
$product = $cfg.productName
$tag = "v$version"

if ($Local -and $Upload) { throw "-Local nao publica nada: tire o -Upload." }
if (-not $Local) {
  if ($Repo -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') { throw "Use -Repo no formato dono/repositorio (ou -Local para um instalador de teste)." }
  if ($cfg.plugins.updater.pubkey -match 'TODO') { throw "Cole a chave publica em plugins.updater.pubkey (tauri.conf.json) antes de publicar." }
  $endpoint = @($cfg.plugins.updater.endpoints)[0]
  if ($endpoint -match 'OWNER/REPO') { throw "Troque OWNER/REPO pelo seu repositorio em plugins.updater.endpoints (tauri.conf.json)." }
  if ($endpoint -notlike "https://github.com/$Repo/*") { Write-Warning "O endpoint ($endpoint) nao aponta para $Repo." }
}
if ($NoKit -and $ReuseKit) { throw "Use -NoKit ou -ReuseKit, nao os dois." }

if ($NotesFile) { $Notes = Get-Content $NotesFile -Raw -Encoding UTF8 }
$Notes = ($Notes -replace "`r`n", "`n").Trim()
if (-not $Local -and -not $Notes) { throw "Faltam as novidades da versao: use -Notes ou -NotesFile (vao no latest.json e na pagina da release)." }

# CARGO_TARGET_DIR (ex.: com o launcher de target\release aberto, que trava o exe) muda onde sai o instalador
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "src-tauri\target" }
$bundle = Join-Path $targetDir "release\bundle\nsis"

$kitDirRes = Join-Path $root "src-tauri\resources\kit"
$bundleKit = Join-Path $PSScriptRoot "bundle-kit.ps1"
# Copia portatil: o exe da build, os recursos como o instalador leva (bundle.resources: so os arquivos
# do primeiro nivel de cada pasta, como o glob "pasta/*") e o marcador portatil.txt. Fora do fluxo NSIS.
function New-PortableZip {
  $exe = Join-Path $targetDir "release\shieldsix.exe"
  if (-not (Test-Path -LiteralPath $exe)) { throw "Falta $exe para a copia portatil (a build rodou?)." }
  $mark = Join-Path $PSScriptRoot "portatil.txt"
  if (-not (Test-Path -LiteralPath $mark)) { throw "Falta scripts\portatil.txt (o marcador da copia portatil)." }
  $zipName = "${product}_${version}_x64-portatil.zip"
  $zipPath = Join-Path $bundle $zipName
  Remove-Item -LiteralPath $zipPath -ErrorAction SilentlyContinue
  Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
  $zip = [IO.Compression.ZipFile]::Open($zipPath, [IO.Compression.ZipArchiveMode]::Create)
  try {
    $add = {
      param($src, $name)
      # zips (kit, payload) ja vem comprimidos: guardados como estao
      $lvl = if ($src -like '*.zip') { [IO.Compression.CompressionLevel]::NoCompression } else { [IO.Compression.CompressionLevel]::Optimal }
      $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $src, $name, $lvl)
    }
    & $add $exe "shieldsix.exe"
    & $add $mark "portatil.txt"
    $n = 0
    foreach ($r in @($cfg.bundle.resources)) {
      $rel = ([string]$r) -replace '/', '\'
      if ($rel -notmatch '^(.+)\\\*$') { throw "Recurso do bundle fora do formato pasta/* ($r): ajuste New-PortableZip." }
      $dir = Join-Path $root ("src-tauri\" + $Matches[1])
      foreach ($f in @(Get-ChildItem -LiteralPath $dir -File -ErrorAction SilentlyContinue)) {
        & $add $f.FullName (($Matches[1] -replace '\\', '/') + "/" + $f.Name)
        $n++
      }
    }
  } finally {
    $zip.Dispose()
  }
  $h = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
  $sha = "$zipPath.sha256"
  [IO.File]::WriteAllText($sha, "$h  $zipName`n", (New-Object Text.ASCIIEncoding))
  Write-Host ("Copia portatil: {0} ({1:N1} MB, {2} recurso(s)), SHA-256 {3}" -f $zipName, ((Get-Item -LiteralPath $zipPath).Length / 1MB), $n, $h)
  return @($zipPath, $sha)
}

function Get-KitZips { @(Get-ChildItem -LiteralPath $kitDirRes -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'duke-kit*.zip' }) }

# gh escreve avisos e erros no stderr: no PowerShell 5.1, com $ErrorActionPreference = "Stop", isso
# vira erro e aborta o script (ex.: "release not found" de uma tag nova). Aqui o Stop fica so fora:
# cada chamada roda com Continue local e quem decide e o codigo de saida.
function Invoke-GhQuiet {
  param([string[]]$GhArgs)
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    $out = @(& gh @GhArgs 2>&1 | ForEach-Object { "$_" })
    $code = $LASTEXITCODE
  } finally {
    $ErrorActionPreference = $prev
  }
  return [pscustomobject]@{ Code = $code; Text = ($out -join "`n").Trim() }
}

# Mesmo cuidado, mas a saida do gh vai para a tela (progresso do upload, link da release).
function Invoke-Gh {
  param([string[]]$GhArgs)
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    & gh @GhArgs | Out-Host
    $code = $LASTEXITCODE
  } finally {
    $ErrorActionPreference = $prev
  }
  return $code
}

# A release da tag ja existe? $false so quando o GitHub diz que nao existe; qualquer outra falha
# (gh sem login, rede, repositorio errado) para o script com a mensagem do gh.
function Test-GhRelease {
  param([string]$Tag, [string]$Repo)
  $r = Invoke-GhQuiet @('release', 'view', $Tag, '--repo', $Repo, '--json', 'tagName')
  if ($r.Code -eq 0) { return $true }
  if ($r.Text -match 'release not found') { return $false }
  throw "gh release view $Tag falhou (codigo $($r.Code)): $($r.Text)"
}

if (-not $SkipBuild) {
  if (Get-Process larp -ErrorAction SilentlyContinue) { throw "O LARP esta aberto: feche o jogo antes de gerar o instalador." }
  # o kit vai dentro do instalador: empacotado agora (ou o que ja esta la, conferido de novo)
  if ($NoKit) {
    foreach ($z in Get-KitZips) { throw "-NoKit, mas $($z.Name) esta em src-tauri\resources\kit e iria junto: tire-o de la." }
    Write-Warning "Instalador SEM o kit: o assistente vai pedir o zip do kit."
  } elseif ($ReuseKit) {
    $zips = Get-KitZips
    if ($zips.Count -ne 1) { throw "-ReuseKit precisa de exatamente um duke-kit*.zip em src-tauri\resources\kit (achei $($zips.Count))." }
    & $bundleKit -Check $zips[0].FullName
  } else {
    if ($KitDir) { $null = & $bundleKit -KitDir $KitDir } else { $null = & $bundleKit }
  }
  if (-not $NoKit) {
    $zips = Get-KitZips
    if ($zips.Count -ne 1 -or -not (Test-Path -LiteralPath "$($zips[0].FullName).sha256")) { throw "O kit empacotado nao esta pronto em src-tauri\resources\kit (zip + .sha256)." }
    Write-Host ("Kit no instalador: {0} ({1:N1} MB)" -f $zips[0].Name, ($zips[0].Length / 1MB))
  }
}

if (-not $SkipBuild) {
  # o payload da build vai no instalador: tem que ser o que o SHA256SUMS diz (gerado pelo build-larp-payload.ps1)
  $larpRes = Join-Path $root "src-tauri\resources\larp"
  $sums = Join-Path $larpRes "SHA256SUMS"
  if (-not (Test-Path -LiteralPath $sums)) { throw "Falta src-tauri\resources\larp\SHA256SUMS: rode scripts\build-larp-payload.ps1." }
  $want = @{}
  foreach ($ln in (Get-Content -LiteralPath $sums)) { if ($ln -match '^([0-9a-fA-F]{64})\s+\*?(\S+)\s*$') { $want[$Matches[2]] = $Matches[1].ToLowerInvariant() } }
  foreach ($f in 'payload.zip', 'MANIFEST.json') {
    $p = Join-Path $larpRes $f
    if (-not $want.ContainsKey($f)) { throw "SHA256SUMS nao lista $f." }
    if (-not (Test-Path -LiteralPath $p)) { throw "Falta src-tauri\resources\larp\$f." }
    $got = (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($got -ne $want[$f]) { throw "src-tauri\resources\larp\$f nao confere com SHA256SUMS ($got, esperado $($want[$f])): refaca o payload." }
  }
  Write-Host "Payload da build conferido (payload.zip e MANIFEST.json batem com SHA256SUMS)."
}

if (-not $SkipBuild -and $Local) {
  # instalador de teste: a tauri.conf.json tem createUpdaterArtifacts true (o atualizador precisa),
  # entao aqui ele e desligado so nesta build (--config): nao pede chave nem assina, nao sai .sig
  $overLocal = Join-Path ([IO.Path]::GetTempPath()) "shieldsix-local.conf.json"
  '{ "bundle": { "createUpdaterArtifacts": false } }' | Set-Content -LiteralPath $overLocal -Encoding ASCII
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
  $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
  $sep = [char]0x1f
  $env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$cargoHome=/cargo",
    "--remap-path-prefix=$rustupHome=/rustup",
    "--remap-path-prefix=$root=/src"
  ) -join $sep
  . (Join-Path $PSScriptRoot "fluxer-env.ps1")
  Enable-FluxerEnv   # webhook dos relatorios so no ambiente desta build
  Push-Location $root
  try {
    $ErrorActionPreference = 'Continue'
    & npx tauri build --config $overLocal
    if ($LASTEXITCODE -ne 0) { throw "tauri build falhou (codigo $LASTEXITCODE)." }
  } finally {
    $ErrorActionPreference = 'Stop'
    Disable-FluxerEnv
    Pop-Location
    Remove-Item -LiteralPath $overLocal -ErrorAction SilentlyContinue
  }
}

if ($Local) {
  $setup = Get-ChildItem -LiteralPath $bundle -Filter "${product}_${version}_*-setup.exe" | Select-Object -First 1
  if (-not $setup) { throw "Instalador ${product}_${version}_*-setup.exe nao encontrado em bundle\nsis." }
  Write-Host "Instalador local (sem assinatura do atualizador, nada publicado): $($setup.FullName)"
  Write-Host ("  {0:N1} MB" -f ($setup.Length / 1MB))
  $null = New-PortableZip
  return
}

if (-not $SkipBuild) {
  if (-not $env:TAURI_SIGNING_PRIVATE_KEY) {
    throw "Defina TAURI_SIGNING_PRIVATE_KEY (conteudo da chave ou caminho do arquivo, fora do repositorio) antes de rodar."
  }
  $keyPath = $env:TAURI_SIGNING_PRIVATE_KEY
  if ((Test-Path -LiteralPath $keyPath -ErrorAction SilentlyContinue) -and ((Resolve-Path -LiteralPath $keyPath).Path -like "$root*")) {
    throw "A chave privada esta dentro da pasta do projeto. Mova para fora (ex.: %USERPROFILE%\.tauri) e nunca suba para o git."
  }
  # liga os artefatos do atualizador so nesta build (a build normal nao precisa da chave)
  $over = Join-Path ([IO.Path]::GetTempPath()) "shieldsix-release.conf.json"
  '{ "bundle": { "createUpdaterArtifacts": true } }' | Set-Content -LiteralPath $over -Encoding ASCII
  # tira caminhos da maquina (usuario, pasta do projeto) do exe: as mensagens de panico do Rust
  # guardam o caminho de cada fonte; com o remap ficam /cargo, /rustup e /src.
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
  $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
  $sep = [char]0x1f
  $env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$cargoHome=/cargo",
    "--remap-path-prefix=$rustupHome=/rustup",
    "--remap-path-prefix=$root=/src"
  ) -join $sep
  . (Join-Path $PSScriptRoot "fluxer-env.ps1")
  Enable-FluxerEnv   # webhook dos relatorios so no ambiente desta build
  Push-Location $root
  try {
    $ErrorActionPreference = 'Continue'   # o tauri escreve "Info ..." no stderr
    & npx tauri build --config $over
    if ($LASTEXITCODE -ne 0) { throw "tauri build falhou (codigo $LASTEXITCODE)." }
  } finally {
    Disable-FluxerEnv
    Pop-Location
    Remove-Item -LiteralPath $over -ErrorAction SilentlyContinue
  }
}

$setup = Get-ChildItem -LiteralPath $bundle -Filter "${product}_${version}_*-setup.exe" | Select-Object -First 1
if (-not $setup) { throw "Instalador ${product}_${version}_*-setup.exe nao encontrado em bundle\nsis." }
$sigFile = "$($setup.FullName).sig"
if (-not (Test-Path -LiteralPath $sigFile)) { throw "Falta $($setup.Name).sig: a build rodou sem TAURI_SIGNING_PRIVATE_KEY?" }
$signature = (Get-Content -LiteralPath $sigFile -Raw).Trim()

# o GitHub troca espacos do nome do arquivo por pontos
$asset = $setup.Name -replace ' ', '.'
$url = "https://github.com/$Repo/releases/download/$tag/$asset"
$entry = [ordered]@{ signature = $signature; url = $url }
$latest = [ordered]@{
  version   = $version
  notes     = $Notes
  pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  platforms = [ordered]@{ "windows-x86_64" = $entry; "windows-x86_64-nsis" = $entry }
}
$latestPath = Join-Path $bundle "latest.json"
$json = $latest | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($latestPath, $json, (New-Object Text.UTF8Encoding $false))
Write-Host "latest.json gravado: $latestPath"
# <instalador>.sha256 (sha256sum), para quem baixa conferir na mao
$shaPath = "$($setup.FullName).sha256"
$setupHash = (Get-FileHash -LiteralPath $setup.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText($shaPath, "$setupHash  $asset`n", (New-Object Text.ASCIIEncoding))
Write-Host "SHA-256 do instalador: $setupHash ($([IO.Path]::GetFileName($shaPath)))"
# copia portatil (zip) ao lado do instalador; o latest.json continua so com o instalador
$portable = New-PortableZip

# catalogo de mods: o launcher le releases/latest/download/mods.json, entao toda release que vira Latest
# leva o mods.json; os zips que ele aponta para ESTA tag sobem junto (os de tags antigas ficam la)
$modsJson = Join-Path $root "release\mods.json"
$modAssets = @()
if (Test-Path -LiteralPath $modsJson) {
  $cat = Get-Content -LiteralPath $modsJson -Raw -Encoding UTF8 | ConvertFrom-Json
  foreach ($m in @($cat.mods)) {
    $u = [string]$m.package.url
    if ($u -notlike "https://github.com/$Repo/releases/download/$tag/*") { continue }
    $zf = Join-Path $root ("release\" + [IO.Path]::GetFileName($u))
    if (-not (Test-Path -LiteralPath $zf)) { throw "mods.json aponta $($m.id) para $tag, mas falta $zf." }
    $zh = (Get-FileHash -LiteralPath $zf -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($zh -ne ([string]$m.package.sha256).ToLowerInvariant() -or (Get-Item -LiteralPath $zf).Length -ne [int64]$m.package.bytes) { throw "$([IO.Path]::GetFileName($zf)) nao confere com o sha256/bytes do mods.json." }
    $modAssets += $zf
  }
  Write-Host "Catalogo: release\mods.json + $($modAssets.Count) zip(s) de mod desta tag."
} else {
  Write-Warning "Sem release\mods.json: com esta release como Latest o catalogo de mods do launcher da 404."
}
Write-Host "Instalador: $($setup.Name)  ($([math]::Round($setup.Length / 1MB, 1)) MB)"

if ($Upload) {
  if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { throw "gh (GitHub CLI) nao encontrado: suba os arquivos pela pagina da release." }
  $files = @($setup.FullName, $sigFile, $shaPath, $latestPath) + $portable
  if (Test-Path -LiteralPath $modsJson) { $files += $modsJson }
  $files += $modAssets
  if (-not (Test-GhRelease $tag $Repo)) {
    # rascunho primeiro: so vira Latest depois que todos os arquivos estao la
    $nf = Join-Path ([IO.Path]::GetTempPath()) "shieldsix-notes.md"
    [IO.File]::WriteAllText($nf, $Notes, (New-Object Text.UTF8Encoding $false))
    $rc = Invoke-Gh @('release', 'create', $tag, '--repo', $Repo, '--draft', '--title', "$product $tag", '--notes-file', $nf)
    Remove-Item -LiteralPath $nf -ErrorAction SilentlyContinue
    if ($rc -ne 0) { throw "gh release create falhou." }
  }
  $rc = Invoke-Gh (@('release', 'upload', $tag) + @($files) + @('--repo', $Repo, '--clobber'))
  if ($rc -ne 0) { throw "gh release upload falhou (a release continua como rascunho/sem mudar a Latest se era nova)." }
  $rc = Invoke-Gh @('release', 'edit', $tag, '--repo', $Repo, '--draft=false', '--latest')
  if ($rc -ne 0) { throw "gh release edit --draft=false --latest falhou: libere a release $tag pela pagina." }
  Write-Host "Release $tag publicada (Latest) em https://github.com/$Repo/releases/tag/$tag"
} else {
  $names = @($setup.Name, "$($setup.Name).sig", "$($setup.Name).sha256", "latest.json") + @($portable | ForEach-Object { [IO.Path]::GetFileName($_) })
  if (Test-Path -LiteralPath $modsJson) { $names += "release\mods.json" }
  $names += @($modAssets | ForEach-Object { "release\" + [IO.Path]::GetFileName($_) })
  Write-Host "Suba para a release $tag do GitHub (como rascunho, e so libere no fim): $($names -join ', ') (ou rode de novo com -Upload)."
}
