<#
.SYNOPSIS
  Empacota o kit DUKE-LARP-XESS para ir dentro do instalador do ShieldSix.

.DESCRIPTION
  1. Copia o kit para uma pasta temporaria, sem o estado deste PC (Backups, Diagnostics,
     Configurations), sem as pastas de trabalho dos mods (Mods\_*), sem out\ e obj\ dos mods e sem .git.
  2. Roda o `duke.ps1 export` DESSA COPIA: o zip sai na pasta temporaria. A pasta do LARP e o kit
     de verdade nao sao escritos.
  3. Grava DUKE-LARP-XESS/VERSION no zip: o arquivo VERSION do kit, se houver; senao a data do
     arquivo mais novo do zip (aaaa.m.d.HHmm), que so muda quando algum arquivo muda.
  4. Trava de limpeza: falha (e nada e gravado) se o zip tiver o nome do usuario do Windows, o nome
     do PC, caminhos deste PC (C:\Users\..., OneDrive, Desktop\Emuladores), logs, Backups\,
     Diagnostics\, Configurations\, state.json, settings.ini/options.ini/play.log do jogo, mods em
     rascunho (DRAFT), Mods\_*, .git, arquivos locais (*.local.*), ou se faltar Installer\duke.ps1.
     Reprova tambem nome do jogo/personagens (GTA VI, Lucia, Leonida, Rockstar) em nome de entrada ou
     texto, e os mods que ficam so no catalogo (lafy, menu): eles nem entram na copia.
  5. Grava src-tauri\resources\kit\duke-kit-<versao>.zip e .sha256 (apaga os anteriores).

  Build propria (o ShieldSix traz a build do LARP em resources\larp): o kit vai sem Versoes\ (pacotes
  oficiais, so para desenvolvimento), sem as DLLs da Intel em XeSS\ e XeLL\ (nao redistribuidas: o
  launcher baixa do site da Intel e o kit as recebe dali) e com Fonte\ so da build que vai junto
  (BUILD-NATIVA.json sem textos internos e as notas; sem larp.exe, patches, diff nem logs).

  -Check <zip> so passa um zip ja pronto pela trava (e confere o .sha256 ao lado, se houver).

.EXAMPLE
  .\scripts\bundle-kit.ps1
  .\scripts\bundle-kit.ps1 -KitDir D:\Larp\DUKE-LARP-XESS
  .\scripts\bundle-kit.ps1 -Check .\src-tauri\resources\kit\duke-kit-2026.12.10.1430.zip
#>
[CmdletBinding()]
param(
  # A pasta do kit (com Installer\duke.ps1). Padrao: $env:DUKE_KIT_DIR ou ..\Larp\DUKE-LARP-XESS
  [string]$KitDir = "",
  # Onde gravar o zip. Padrao: src-tauri\resources\kit
  [string]$OutDir = "",
  # So confere um zip ja pronto
  [string]$Check = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$Latin1 = [Text.Encoding]::GetEncoding(28591)
$ZipRoot = "DUKE-LARP-XESS"

# ------------------------------------------------------------------ trava de limpeza

# Texto (onde um caminho C:\Users\<qualquer> ja e vazamento) x binario (DLL de terceiros pode ter o
# caminho da maquina de quem compilou: so o nome DESTE usuario/PC reprova).
$TextExt = @('.txt', '.md', '.json', '.ps1', '.psm1', '.bat', '.cmd', '.ini', '.cfg', '.conf', '.xml', '.yml', '.yaml', '.toml', '.csv', '.html', '.htm', '.rs', '.c', '.cc', '.cpp', '.h', '.hpp', '.cs', '.py', '.js', '.ts', '.patch', '.diff', '.sln', '.vcxproj', '.props', '.targets', '.cmake', '.lock', '.reg', '.log', '')

function Get-Needles {
  $n = New-Object Collections.Generic.List[string]
  foreach ($s in @($env:USERNAME, $env:COMPUTERNAME)) {
    if ($s -and $s.Length -ge 3) { $n.Add($s) }
  }
  # pastas deste PC ("OneDrive" sozinho aparece em texto comum e em "NoneDriver": so como caminho)
  foreach ($s in @('OneDrive\', 'OneDrive/', 'OneDrive\\', 'OneDrive - ', 'Emuladores\', 'Emuladores/', 'Emuladores\\', 'larp-duke')) { $n.Add($s) }
  if ($env:USERPROFILE) { $n.Add($env:USERPROFILE); $n.Add(($env:USERPROFILE -replace '\\', '/')) }
  ,$n
}

# Nome do jogo e dos personagens (decisao do dono): nao vai no kit embutido, nem em nome de arquivo nem
# em texto. Mod de terceiros que leva esses nomes fica so no catalogo de mods (o launcher baixa).
$GameNames = [regex]'(?i)gta[\s_.-]?(6|vi)(?![a-z])|\blucia\b|\bleonida\b|rockstar'
# Mods que saem do kit embutido e ficam so no catalogo (release\mods.json): lafy (a pasta de dados da
# radio tem o nome do jogo e o Lafy.asi le esse nome fixo) e menu (locales, locations.txt e avisos de
# licenca do proprio mod citam o jogo).
$CatalogOnly = @('lafy', 'menu')

# Um caminho de pasta de usuario de verdade (nao um exemplo como C:\Users\<voce> ou %USERPROFILE%).
$UsersPath = [regex]'(?i)[a-z]:(?:\\\\|\\|/)users(?:\\\\|\\|/)(?![<%{$\[])'

function Test-KitZip([string]$zip) {
  $bad = New-Object Collections.Generic.List[string]
  $warn = New-Object Collections.Generic.List[string]
  $needles = Get-Needles
  $hasDuke = $false
  $hasVersion = $false
  $count = 0
  $z = [IO.Compression.ZipFile]::OpenRead($zip)
  try {
    foreach ($e in $z.Entries) {
      $count++
      $name = $e.FullName -replace '\\', '/'
      $low = $name.ToLowerInvariant()
      if ($name.EndsWith('/')) { continue }
      if (-not $low.StartsWith(($ZipRoot.ToLowerInvariant()) + '/')) { $bad.Add("fora de $ZipRoot/: $name"); continue }
      $rel = $name.Substring($ZipRoot.Length + 1)
      $relLow = $rel.ToLowerInvariant()
      $segs = @($relLow -split '/')
      $leaf = $segs[-1]
      if ($rel -eq 'Installer/duke.ps1') { $hasDuke = $true }
      if ($rel -eq 'VERSION') { $hasVersion = $true }
      if ($rel -match '(^|/)\.\.(/|$)' -or $rel -match '^[A-Za-z]:' -or $rel.StartsWith('/')) { $bad.Add("caminho inseguro: $name") }
      if ($segs[0] -in 'backups', 'diagnostics', 'configurations') { $bad.Add("estado deste PC: $name") }
      if ($segs[0] -eq 'versoes') { $bad.Add("pacote oficial (Versoes\, so desenvolvimento): $name") }
      if ($segs.Count -ge 2 -and $segs[0] -in 'xess', 'xell' -and $leaf -like '*.dll') { $bad.Add("DLL da Intel (nao redistribuida; o launcher baixa): $name") }
      if ($segs.Count -ge 3 -and $segs[0] -eq 'fonte' -and ($leaf -eq 'larp.exe' -or $leaf -like '*.diff' -or $leaf -like '*.patch' -or $segs -contains 'patches')) { $bad.Add("fonte da build (vai no payload, nao no kit): $name") }
      if ($segs -contains '.git' -or $segs -contains '.vs') { $bad.Add("pasta local (.git/.vs): $name") }
      if ($segs.Count -ge 2 -and $segs[0] -eq 'mods' -and $segs[1].StartsWith('_')) { $bad.Add("pasta de trabalho de mod (Mods\_*): $name") }
      if ($leaf -like '*.log') { $bad.Add("log: $name") }
      if ($leaf -in 'state.json', 'settings.ini', 'options.ini', 'play.log') { $bad.Add("dado deste PC/do jogo: $name") }
      if ($leaf -like '*.local.*' -or $leaf -like '*.local' -or $leaf -like '*.duke-new' -or $leaf -like '*.user' -or $leaf -like '*.suo') { $bad.Add("arquivo local: $name") }
      if ($GameNames.IsMatch($rel)) { $bad.Add("nome do jogo/personagem no caminho: $name") }
      if ($segs.Count -ge 2 -and $segs[0] -eq 'mods' -and $CatalogOnly -contains $segs[1]) { $bad.Add("mod so do catalogo ($($segs[1])): $name") }
      # le o conteudo uma vez: mods em rascunho e vazamentos
      $s = $e.Open()
      try {
        $ms = New-Object IO.MemoryStream
        $s.CopyTo($ms)
        $bytes = $ms.ToArray()
      } finally { $s.Dispose() }
      $ascii = $Latin1.GetString($bytes)
      if ($segs.Count -eq 3 -and $segs[0] -eq 'mods' -and $leaf -eq 'manifest.json') {
        try {
          $m = [Text.Encoding]::UTF8.GetString($bytes).TrimStart([char]0xFEFF) | ConvertFrom-Json
          if ("$($m.status)" -match '^\s*DRAFT') { $bad.Add("mod em rascunho (DRAFT): $name") }
        } catch { $bad.Add("manifest.json ilegivel: $name") }
      }
      # Runtimes\<id>: rascunho ou candidato nao vai no kit (o duke.ps1 export ja pula; aqui e a trava)
      if ($segs.Count -eq 3 -and $segs[0] -eq 'runtimes' -and $leaf -eq 'manifest.json') {
        try {
          $m = [Text.Encoding]::UTF8.GetString($bytes).TrimStart([char]0xFEFF) | ConvertFrom-Json
          if ("$($m.status)" -match '^\s*(DRAFT|candidate)') { $bad.Add("runtime em rascunho/candidato ($($m.status)): $name") }
        } catch { $bad.Add("manifest.json ilegivel: $name") }
      }
      foreach ($n in $needles) {
        if ($ascii.IndexOf($n, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $bad.Add("contem '$n': $name"); continue }
        $n16 = $Latin1.GetString([Text.Encoding]::Unicode.GetBytes($n))
        if ($ascii.IndexOf($n16, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $bad.Add("contem '$n' (UTF-16): $name") }
      }
      $ext = [IO.Path]::GetExtension($leaf)
      if ($TextExt -contains $ext) {
        $gm = $GameNames.Match([Text.Encoding]::UTF8.GetString($bytes))
        if ($gm.Success) { $bad.Add("nome do jogo/personagem em texto ('$($gm.Value)'): $name") }
        $m2 = $UsersPath.Match($ascii)
        if ($m2.Success) {
          $at = [Math]::Max(0, $m2.Index - 20)
          $bad.Add("caminho de pasta de usuario em texto: $name (...$($ascii.Substring($at, [Math]::Min(60, $ascii.Length - $at)) -replace '[\r\n]', ' ')...)")
        }
      } elseif ($UsersPath.IsMatch($ascii)) {
        $warn.Add("binario com C:\Users\ (de quem compilou, nao deste PC): $name")
      }
    }
  } finally { $z.Dispose() }
  if (-not $hasDuke) { $bad.Add("falta $ZipRoot/Installer/duke.ps1") }
  [pscustomobject]@{ ok = ($bad.Count -eq 0); bad = $bad; warn = $warn; entries = $count; hasVersion = $hasVersion }
}

function Show-Gate($g, [string]$zip) {
  foreach ($w in $g.warn) { Write-Warning $w }
  if (-not $g.ok) {
    foreach ($b in $g.bad) { Write-Host "  REPROVADO: $b" -ForegroundColor Red }
    throw "Trava de limpeza reprovou $([IO.Path]::GetFileName($zip)) ($($g.bad.Count) achado(s)): nada foi gravado."
  }
  Write-Host "Trava de limpeza: OK ($($g.entries) entradas, $($g.warn.Count) aviso(s); procurado: usuario, PC, caminhos, logs, estado, rascunhos, .git, locais, nome do jogo, mods so do catalogo)."
}

function Get-ZipVersion([string]$zip) {
  $z = [IO.Compression.ZipFile]::OpenRead($zip)
  try {
    $e = $z.GetEntry("$ZipRoot/VERSION")
    if (-not $e) { return $null }
    $r = New-Object IO.StreamReader($e.Open())
    try { return ($r.ReadToEnd() -split "`n")[0].Trim().TrimStart([char]0xFEFF) } finally { $r.Dispose() }
  } finally { $z.Dispose() }
}

if ($Check) {
  $zip = (Resolve-Path -LiteralPath $Check).Path
  $g = Test-KitZip $zip
  Show-Gate $g $zip
  $side = "$zip.sha256"
  if (Test-Path -LiteralPath $side) {
    $want = ((Get-Content -LiteralPath $side -Raw) -split '\s+' | Where-Object { $_ -match '^[0-9a-fA-F]{64}$' } | Select-Object -First 1)
    $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
    if (-not $want -or $want.ToUpperInvariant() -ne $got) { throw "$([IO.Path]::GetFileName($side)) nao confere com o zip." }
    Write-Host "SHA-256 confere: $($got.ToLowerInvariant())"
  } else { Write-Warning "sem $([IO.Path]::GetFileName($side)): o launcher nao instala esse zip." }
  if (-not $g.hasVersion) { Write-Warning "o zip nao tem $ZipRoot/VERSION: o launcher nao sabe a versao dele." }
  Write-Host ("{0}: {1:N1} MB, versao {2}" -f [IO.Path]::GetFileName($zip), ((Get-Item -LiteralPath $zip).Length / 1MB), (Get-ZipVersion $zip))
  return
}

# ------------------------------------------------------------------ exportar de uma copia

if (-not $KitDir) { $KitDir = if ($env:DUKE_KIT_DIR) { $env:DUKE_KIT_DIR } else { Join-Path (Split-Path -Parent $root) "Larp\$ZipRoot" } }
if (-not (Test-Path -LiteralPath (Join-Path $KitDir 'Installer\duke.ps1'))) { throw "Kit nao encontrado em $KitDir (falta Installer\duke.ps1). Use -KitDir." }
$Kit = (Resolve-Path -LiteralPath $KitDir).Path.TrimEnd('\')
if (-not $OutDir) { $OutDir = Join-Path $root "src-tauri\resources\kit" }
if (-not (Test-Path -LiteralPath $OutDir)) { $null = New-Item -ItemType Directory -Path $OutDir }
$OutDir = (Resolve-Path -LiteralPath $OutDir).Path

$work = Join-Path ([IO.Path]::GetTempPath()) ("shieldsix-kit-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$stage = Join-Path $work $ZipRoot
function Invoke-Robocopy([string]$from, [string]$to, [string[]]$xd) {
  $a = @($from, $to, '/E', '/R:1', '/W:1', '/NFL', '/NDL', '/NJH', '/NJS', '/NP')
  if ($xd.Count) { $a += '/XD'; $a += $xd }
  $null = & robocopy @a
  if ($LASTEXITCODE -ge 8) { throw "robocopy falhou ($LASTEXITCODE) copiando $from" }
}

try {
  Write-Host "Copiando o kit para $work (sem o estado deste PC)..."
  $skip = @('Backups', 'Diagnostics', 'Configurations', '.git', '.vs', 'Mods') | ForEach-Object { Join-Path $Kit $_ }
  Invoke-Robocopy $Kit $stage $skip
  $mods = Join-Path $Kit 'Mods'
  if (Test-Path -LiteralPath $mods) {
    foreach ($d in @(Get-ChildItem -LiteralPath $mods -Directory)) {
      if ($d.Name.StartsWith('_')) { continue }
      if ($CatalogOnly -contains $d.Name.ToLowerInvariant()) { Write-Host "Mods\$($d.Name): so no catalogo de mods, fora do kit embutido."; continue }
      # qualquer outro mod com o nome do jogo/personagens (nome de arquivo ou texto) tambem fica fora
      $hit = $null
      foreach ($f in @(Get-ChildItem -LiteralPath $d.FullName -Recurse -File -Force)) {
        $relf = $f.FullName.Substring($d.FullName.Length + 1)
        if ($GameNames.IsMatch($relf)) { $hit = $relf; break }
        if ($TextExt -contains $f.Extension.ToLowerInvariant() -and $GameNames.IsMatch([IO.File]::ReadAllText($f.FullName))) { $hit = $relf; break }
      }
      if ($hit) { Write-Warning "Mods\$($d.Name) cita o jogo/personagens ($hit): fora do kit embutido (publique no catalogo)."; continue }
      Invoke-Robocopy $d.FullName (Join-Path $stage "Mods\$($d.Name)") @('out', 'obj', '.git', '.vs')
    }
  }
  foreach ($d in 'Backups', 'Diagnostics', 'Configurations') {
    if (Test-Path -LiteralPath (Join-Path $stage $d)) { throw "a copia levou $d\: parei." }
  }

  # build propria: sem Versoes\, sem DLLs da Intel, Fonte\ so da build que o launcher traz
  $versoes = Join-Path $stage 'Versoes'
  if (Test-Path -LiteralPath $versoes) { Remove-Item -LiteralPath $versoes -Recurse -Force }
  foreach ($d in 'XeSS', 'XeLL') {
    $dd = Join-Path $stage $d
    if (Test-Path -LiteralPath $dd) { Get-ChildItem -LiteralPath $dd -Recurse -File -Filter '*.dll' | Remove-Item -Force }
  }
  $payloadMan = Join-Path $root 'src-tauri\resources\larp\MANIFEST.json'
  $keepFonte = $null
  if (Test-Path -LiteralPath $payloadMan) { $keepFonte = "$(((Get-Content -LiteralPath $payloadMan -Raw -Encoding UTF8) | ConvertFrom-Json).build.folder)" }
  $fonte = Join-Path $stage 'Fonte'
  if (Test-Path -LiteralPath $fonte) {
    foreach ($d in @(Get-ChildItem -LiteralPath $fonte)) {
      if (-not $keepFonte -or $d.Name -ne $keepFonte) { Remove-Item -LiteralPath $d.FullName -Recurse -Force; continue }
      # so o manifesto e as notas
      foreach ($f in @(Get-ChildItem -LiteralPath $d.FullName)) {
        $keep = ($f.Name -eq 'BUILD-NATIVA.json') -or ($f.Name -like 'NOTAS*.txt') -or ($f.PSIsContainer -and $f.Name -eq 'notas-lotes')
        if (-not $keep) { Remove-Item -LiteralPath $f.FullName -Recurse -Force }
      }
      # textos internos (caminhos e nomes da maquina de build) fora do manifesto
      $bn = Join-Path $d.FullName 'BUILD-NATIVA.json'
      if (Test-Path -LiteralPath $bn) {
        $lines = [IO.File]::ReadAllLines($bn)
        $clean = @($lines | Where-Object { $_ -notmatch 'larp-duke' })
        # a linha antes de uma removida pode ter ficado com virgula sobrando antes de } ou ]
        $text = ($clean -join "`r`n") -replace ',(\s*[}\]])', '$1'
        $null = $text | ConvertFrom-Json
        [IO.File]::WriteAllText($bn, $text, (New-Object Text.UTF8Encoding $false))
      }
    }
  }
  # notas e docs de desenvolvimento citam a pasta de trabalho da maquina de build: vira <pasta-de-trabalho>
  foreach ($f in @(Get-ChildItem -LiteralPath $stage -Recurse -File | Where-Object { $TextExt -contains $_.Extension.ToLowerInvariant() })) {
    $bytes = [IO.File]::ReadAllBytes($f.FullName)
    if ($Latin1.GetString($bytes).IndexOf('larp-duke', [StringComparison]::OrdinalIgnoreCase) -lt 0) { continue }
    $hasBom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
    $t = [Text.Encoding]::UTF8.GetString($bytes, $(if ($hasBom) { 3 } else { 0 }), $bytes.Length - $(if ($hasBom) { 3 } else { 0 }))
    $t = $t -replace '(?i)[a-z]:\\larp-duke', '<pasta-de-trabalho>' -replace '(?i)larp-duke', '<pasta-de-trabalho>'
    [IO.File]::WriteAllText($f.FullName, $t, (New-Object Text.UTF8Encoding $hasBom))
  }

  Write-Host "Rodando duke.ps1 export na copia..."
  $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
  $ErrorActionPreference = 'Continue'
  & $ps -NoProfile -ExecutionPolicy Bypass -File (Join-Path $stage 'Installer\duke.ps1') export 2>&1 | ForEach-Object { Write-Host "  $_" }
  $code = $LASTEXITCODE
  $ErrorActionPreference = 'Stop'
  if ($code -ne 0) { throw "duke.ps1 export falhou (codigo $code)." }
  $raw = Get-ChildItem -LiteralPath $work -Filter "$ZipRoot-kit-*.zip" -File | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if (-not $raw) { throw "duke.ps1 export nao gravou o zip em $work." }

  # versao: VERSION do kit, ou a do zip (se o export ja gravar uma), ou a data do arquivo mais novo
  $version = $null
  $vf = Join-Path $Kit 'VERSION'
  if (Test-Path -LiteralPath $vf) { $version = ((Get-Content -LiteralPath $vf -Raw) -split "`n")[0].Trim().TrimStart([char]0xFEFF) }
  $inZip = Get-ZipVersion $raw.FullName
  if (-not $version -and $inZip) { $version = $inZip }
  if (-not $version) {
    $z = [IO.Compression.ZipFile]::OpenRead($raw.FullName)
    try { $newest = ($z.Entries | ForEach-Object { $_.LastWriteTime.DateTime } | Measure-Object -Maximum).Maximum } finally { $z.Dispose() }
    $version = '{0}.{1}.{2}.{3}' -f $newest.Year, $newest.Month, $newest.Day, $newest.ToString('HHmm')
  }
  if ($version -notmatch '^[0-9]+(\.[0-9]+){0,3}$') { throw "versao do kit invalida: '$version' (use numeros com ponto, ex.: 2026.12.10 ou 1.4.0)." }
  if ($inZip -and $inZip -ne $version) { throw "o zip ja diz VERSION $inZip, diferente de $version." }
  if (-not $inZip) {
    $z = [IO.Compression.ZipFile]::Open($raw.FullName, [IO.Compression.ZipArchiveMode]::Update)
    try {
      $e = $z.CreateEntry("$ZipRoot/VERSION", [IO.Compression.CompressionLevel]::Optimal)
      $w = New-Object IO.StreamWriter($e.Open(), (New-Object Text.UTF8Encoding $false))
      try { $w.Write("$version`r`n") } finally { $w.Dispose() }
    } finally { $z.Dispose() }
  }
  Write-Host "Versao do kit: $version"

  Write-Host "Trava de limpeza..."
  $g = Test-KitZip $raw.FullName
  Show-Gate $g $raw.FullName
  # o suporte a controle PlayStation (Runtimes\SDL3) tem que ir no kit: sem ele o launcher instalado
  # nao tem o SDL3.dll e o assistente mostra o suporte PlayStation como indisponivel
  if (Test-Path -LiteralPath (Join-Path $Kit 'Runtimes\SDL3\manifest.json')) {
    $z = [IO.Compression.ZipFile]::OpenRead($raw.FullName)
    try { $zn = @($z.Entries | ForEach-Object { $_.FullName -replace '\\', '/' }) } finally { $z.Dispose() }
    $lack = @("$ZipRoot/Runtimes/SDL3/manifest.json", "$ZipRoot/Runtimes/SDL3/bin/SDL3.dll", "$ZipRoot/Runtimes/SDL3/licenses/SDL3-LICENSE.txt" | Where-Object { $zn -notcontains $_ })
    if ($lack.Count) { throw "o zip saiu sem $($lack -join ', '): o duke.ps1 export deste kit nao leva Runtimes\ (atualize o duke.ps1). Nada foi gravado." }
  }

  $name = "duke-kit-$version.zip"
  $hash = (Get-FileHash -LiteralPath $raw.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  foreach ($old in @(Get-ChildItem -LiteralPath $OutDir -File | Where-Object { $_.Name -like 'duke-kit*.zip' -or $_.Name -like 'duke-kit*.zip.sha256' })) {
    Remove-Item -LiteralPath $old.FullName -Force
  }
  $dest = Join-Path $OutDir $name
  Copy-Item -LiteralPath $raw.FullName -Destination $dest
  if ((Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash.ToLowerInvariant() -ne $hash) { Remove-Item -LiteralPath $dest -Force; throw "a copia do zip saiu diferente." }
  [IO.File]::WriteAllText("$dest.sha256", "$hash  $name`n", (New-Object Text.ASCIIEncoding))
  $mb = [math]::Round((Get-Item -LiteralPath $dest).Length / 1MB, 1)
  Write-Host "Kit empacotado: $dest"
  Write-Host "  $($g.entries) arquivos, $mb MB, versao $version, sha256 $hash"
  [pscustomobject]@{ zip = $dest; version = $version; sha256 = $hash; mb = $mb; entries = $g.entries; warnings = $g.warn.Count }
} finally {
  Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
