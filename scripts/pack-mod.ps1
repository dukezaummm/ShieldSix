<#
.SYNOPSIS
  Empacota um mod do kit para o catalogo de mods do ShieldSix.

.DESCRIPTION
  Le <ModsDir>\<Id>\manifest.json, confere cada arquivo (tamanho e SHA-256, como o launcher faz),
  gera <OutDir>\<Id>-<versao>.zip com a pasta <Id>\ dentro (manifest.json + arquivos, igual ao kit)
  e imprime o SHA-256, o tamanho e a entrada pronta para colar no catalog.json.
  Trava de limpeza antes de gravar: recusa log, cache, estado, arquivo local, .git e nome/caminho
  deste PC. Nao mexe na pasta do LARP nem no kit: so le. Nao publica nada (-Tag so monta a url).

.EXAMPLE
  .\scripts\pack-mod.ps1 menu -ModsDir "D:\Jogos\Larp\DUKE-LARP-XESS\Mods" -Tag v0.4.0 -NotesPt "Tema novo." -NotesEn "New theme."
#>
param(
  [Parameter(Mandatory = $true, Position = 0)][string]$Id,
  # Pasta Mods do kit (DUKE-LARP-XESS\Mods). Padrao: variavel SHIELDSIX_MODS_DIR.
  [string]$ModsDir = $env:SHIELDSIX_MODS_DIR,
  [string]$OutDir = (Join-Path (Get-Location) "dist-mods"),
  # Repositorio GitHub onde o zip vai como asset de release (dono/repo).
  [string]$Repo = "dukezaummm/ShieldSix",
  # Tag da release; padrao: <id>-v<versao>.
  [string]$Tag = "",
  [string]$MinLauncher = "0.4.0",
  [string]$NotesPt = "",
  [string]$NotesEn = ""
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Fail($msg) { Write-Host "ERRO: $msg" -ForegroundColor Red; exit 1 }

if ($Id -notmatch '^[A-Za-z0-9_-]{1,64}$') { Fail "id invalido: $Id" }
if (-not $ModsDir) { Fail "informe -ModsDir (a pasta DUKE-LARP-XESS\Mods) ou a variavel SHIELDSIX_MODS_DIR" }
$pkg = Join-Path $ModsDir $Id
$manPath = Join-Path $pkg "manifest.json"
if (-not (Test-Path -LiteralPath $manPath -PathType Leaf)) { Fail "nao achei $Id\manifest.json em $ModsDir" }

$m = Get-Content -LiteralPath $manPath -Raw -Encoding UTF8 | ConvertFrom-Json
if ($m.id -ne $Id) { Fail "o manifesto diz id '$($m.id)', nao '$Id'" }
$ver = [string]$m.version
if ($ver -notmatch '^[vV]?\d+(\.\d+){0,2}([-+][0-9A-Za-z.-]+)?$') { Fail "versao '$ver' nao e semver (ex.: 0.11.0)" }
if (-not $m.files -or $m.files.Count -eq 0) { Fail "o manifesto nao lista arquivos" }

# 1. Cada arquivo do manifesto confere (o launcher recusa o pacote inteiro se um nao conferir).
$forbidden = @("duke-larp-xess", "backups", "data", "cache", "logs")
$sha = [System.Security.Cryptography.SHA256]::Create()
foreach ($f in $m.files) {
  $dest = [string]$f.path
  $parts = $dest -split '[\\/]'
  if ($parts -contains ".." -or $parts -contains "." -or $parts -contains "" -or $dest -match ':') { Fail "caminho invalido no manifesto: $dest" }
  if ($forbidden -contains $parts[0].ToLowerInvariant()) { Fail "pasta reservada no manifesto: $dest" }
  $src = if ($f.src) { [string]$f.src } else { $dest }
  $p = Join-Path $pkg ($src -replace '/', '\')
  if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { Fail "falta no pacote: $src" }
  $len = (Get-Item -LiteralPath $p).Length
  if ($len -ne [int64]$f.bytes) { Fail "$src tem $len bytes, o manifesto diz $($f.bytes)" }
  $h = (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($h -ne ([string]$f.sha256).ToLowerInvariant()) { Fail "$src nao confere com o SHA-256 do manifesto (atualize o manifesto)" }
}
Write-Host "Manifesto $Id v$ver`: $($m.files.Count) arquivos conferidos."

# 2. Trava de limpeza (a mesma ideia do bundle-kit.ps1): nada de log, cache, estado, arquivo local,
#    .git ou caminho/nome deste PC entra no zip. Reprova tudo antes de gravar qualquer coisa.
$root = (Resolve-Path -LiteralPath $pkg).Path.TrimEnd('\')
$all = @(Get-ChildItem -LiteralPath $root -Recurse -File -Force)
$Latin1 = [Text.Encoding]::GetEncoding(28591)
$TextExt = @('.txt', '.md', '.json', '.ps1', '.psm1', '.bat', '.cmd', '.ini', '.cfg', '.conf', '.xml', '.yml', '.yaml', '.toml', '.csv', '.html', '.htm', '.rs', '.c', '.cc', '.cpp', '.h', '.hpp', '.cs', '.py', '.js', '.ts', '.patch', '.diff', '.sln', '.vcxproj', '.props', '.targets', '.cmake', '.lock', '.reg', '.log', '')
$UsersPath = [regex]'(?i)[a-z]:(?:\\\\|\\|/)users(?:\\\\|\\|/)(?![<%{$\[])'
$needles = New-Object Collections.Generic.List[string]
foreach ($s in @($env:USERNAME, $env:COMPUTERNAME)) { if ($s -and $s.Length -ge 3) { $needles.Add($s) } }
foreach ($s in @('OneDrive\', 'OneDrive/', 'OneDrive\\', 'OneDrive - ', 'Emuladores\', 'Emuladores/', 'Emuladores\\', 'larp-duke')) { $needles.Add($s) }
if ($env:USERPROFILE) { $needles.Add($env:USERPROFILE); $needles.Add(($env:USERPROFILE -replace '\\', '/')) }
$bad = New-Object Collections.Generic.List[string]
foreach ($fi in $all) {
  $rel = $fi.FullName.Substring($root.Length + 1) -replace '\\', '/'
  $segs = @($rel.ToLowerInvariant() -split '/')
  $leaf = $segs[-1]
  if ($segs -contains '.git' -or $segs -contains '.vs' -or $segs -contains '.vscode') { $bad.Add("pasta local (.git/.vs): $rel") }
  if ($segs.Count -ge 2 -and $segs[0] -in 'backups', 'cache', 'logs', 'diagnostics') { $bad.Add("estado/cache: $rel") }
  if (@($segs | Where-Object { $_.StartsWith('_') }).Count) { $bad.Add("pasta/arquivo de trabalho (_*): $rel") }
  if ($leaf -like '*.log' -or $leaf -like '*.tmp' -or $leaf -like '*.bak' -or $leaf -like '*.old' -or $leaf -like '*.part' -or $leaf -like '*~') { $bad.Add("log/temporario: $rel") }
  if ($leaf -like '*.local.*' -or $leaf -like '*.local' -or $leaf -like '*.duke-new' -or $leaf -like '*.user' -or $leaf -like '*.suo' -or $leaf -like '*.pdb' -or $leaf -like '*.ilk') { $bad.Add("arquivo local/de compilacao: $rel") }
  if ($leaf -in 'state.json', 'settings.ini', 'options.ini', 'play.log', 'thumbs.db', 'desktop.ini', '.ds_store') { $bad.Add("dado deste PC/do jogo: $rel") }
  $ascii = $Latin1.GetString([IO.File]::ReadAllBytes($fi.FullName))
  foreach ($n in $needles) {
    if ($ascii.IndexOf($n, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $bad.Add("contem '$n': $rel"); continue }
    $n16 = $Latin1.GetString([Text.Encoding]::Unicode.GetBytes($n))
    if ($ascii.IndexOf($n16, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $bad.Add("contem '$n' (UTF-16): $rel") }
  }
  if ($TextExt -contains $fi.Extension.ToLowerInvariant()) {
    if ($UsersPath.IsMatch($ascii)) { $bad.Add("caminho de pasta de usuario em texto: $rel") }
  } elseif ($UsersPath.IsMatch($ascii)) {
    Write-Warning "binario com C:\Users\ (de quem compilou, nao deste PC): $rel"
  }
}
if ($bad.Count) {
  foreach ($b in $bad) { Write-Host "  REPROVADO: $b" -ForegroundColor Red }
  Fail "trava de limpeza reprovou $Id ($($bad.Count) achado(s)): nenhum zip foi gravado."
}
Write-Host "Trava de limpeza: OK ($($all.Count) arquivos; procurado: usuario, PC, caminhos, logs, estado, locais, .git)."

# 3. O zip: <id>/ + tudo da pasta do pacote, com barras normais (o launcher recusa entradas absolutas ou com ..).
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$zipName = "$Id-$($ver.TrimStart('v','V')).zip"
$zipPath = Join-Path $OutDir $zipName
if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
$zip = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
try {
  $all | ForEach-Object {
    $rel = $_.FullName.Substring($root.Length + 1) -replace '\\', '/'
    [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, "$Id/$rel", [System.IO.Compression.CompressionLevel]::Optimal)
  }
} finally { $zip.Dispose() }

$bytes = (Get-Item -LiteralPath $zipPath).Length
$zipSha = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
if (-not $Tag) { $Tag = "$Id-v$($ver.TrimStart('v','V'))" }
$url = "https://github.com/$Repo/releases/download/$Tag/$zipName"

$compat = if ($m.compat -and $m.compat.larp -and $m.compat.larp -ne "any") { ,@($m.compat.larp) } else { "any" }
$entry = [ordered]@{
  id           = $Id
  version      = $ver
  title        = [string]$m.title
  min_launcher = $MinLauncher
  larp_compat  = $compat
  notes_pt     = $(if ($NotesPt) { $NotesPt } else { $null })
  notes_en     = $(if ($NotesEn) { $NotesEn } else { $null })
  package      = [ordered]@{ url = $url; sha256 = $zipSha; bytes = $bytes }
}

Write-Host ""
Write-Host "Zip:     $zipPath"
Write-Host "SHA-256: $zipSha"
Write-Host "Bytes:   $bytes"
Write-Host "Tag:     $Tag  (suba o zip como asset da release com essa tag)"
Write-Host ""
Write-Host "Entrada para o catalog.json (dentro de ""mods"": [ ... ]):"
$entry | ConvertTo-Json -Depth 5
