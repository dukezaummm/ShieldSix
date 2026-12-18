<#
.SYNOPSIS
  Builds the ShieldSix build of LARP that ships inside the launcher (src-tauri\resources\larp).

.DESCRIPTION
  The ShieldSix installer carries the whole game layer, as VODKA (scripts/build-release.ps1) and Clancy
  (tools/package.ps1) do: the user installs ShieldSix and points it at their own copy of the game.
  This script makes that payload:

  1. shield.exe (larp.exe until 0.6.1): compiled from the mega tree (-Src, clean checkout, branch mega) with the flags the
     build's BUILD-NATIVA.json names (buildCommand: LARP_BUILD, LARP_COMMIT, x86-64-v3, remapped
     paths), then checked against the manifest's sha256. With -SkipBuild the kit's own copy of that
     build (Fonte\<folder>\shield.exe, or larp.exe in older folders) is taken after the same check.
  2. bin\shader-replace: the build's pack, each file checked against shader-replace.sha256.txt;
     anything named RETIRED is left out.
  3. Our own bin\launch.ps1 and bin\configure.ps1 (scripts\larp-payload, adapted from LarpCity
     v1.3.1, GPL-3.0), series-s.cmd, series-x.cmd, configure.cmd, a BUILD.txt whose first line names
     the ShieldSix build (never "LarpCity" official), a default options.ini (seed: written only when
     the user has none), licences (GPL-3.0, D3D12MA, NIS, libopus, libdeflate, AMD FidelityFX when the
     build carries RCAS and CAS), NOTICE.txt and the
     source offer (SOURCE.txt plus source\changes.diff over the upstream tag).
  4. No DLL of NVIDIA, AMD, Intel or Microsoft: the launcher downloads those from their publishers
     (runtimes.rs, pinned URL and SHA-256).
  5. Writes payload.zip, MANIFEST.json (every file with its SHA-256, the build identity, the source
     offer) and SHA256SUMS into -OutDir, after a scan of every payload file for this PC's user name,
     PC name and folders (ASCII and UTF-16LE). Nothing is written when the scan finds one.

  The kit folder and the mega tree are only read.

  Stage V (Fonte\etapa-V-0.7.7) is built on a different base: VODKA v0.7.7 (branch lane-V). Its
  manifest names that base in upstreamName, upstreamRepo, upstreamTag and upstreamCommit, and the
  BUILD.txt, SOURCE.txt and NOTICE.txt of the payload name it as the GPL source. forBuild stays
  "LarpCity v1.3.1 - Windows NVIDIA": the runtime layout the launcher and the kit check. For V the
  texture cache identity file is crates\larp-formats\src\bcpack\bcpack.rs and must be in LF, the
  shaders RETIRED in crates\larp-gpu\src\retired_shaders.rs are left out of the pack, the pack must
  come out of the build itself and changes.diff must be the diff over the upstream tag.

.EXAMPLE
  .\scripts\build-larp-payload.ps1 -SkipBuild              (stage U, the default)
  .\scripts\build-larp-payload.ps1 -Stage Z -SkipBuild     (the previous build)
  .\scripts\build-larp-payload.ps1 -Stage V -Src C:\larp-duke\lane-V -Target C:\larp-duke\lane-V-target
  .\scripts\build-larp-payload.ps1 -Src D:\src\larp -Target D:\src\larp-target
#>
[CmdletBinding()]
param(
  # The native stage the payload carries: Fonte\etapa-<Stage>-<version> of the kit (U: lot U on Z,
  # folder etapa-U-v1.3.1; V: on VODKA v0.7.7, folder etapa-V-0.7.7).
  [ValidateSet('U', 'Z', 'V')]
  [Alias('Stage')]
  [string]$Etapa = 'U',
  # The kit's native build folder (with BUILD-NATIVA.json, shield.exe or larp.exe, shader-replace\). Default:
  # $env:DUKE_KIT_DIR or ..\Larp\DUKE-LARP-XESS, the one folder Fonte\etapa-<Stage>-[v]<x.y.z>.
  [string]$Fonte = "",
  # The source tree (its licences are copied; compiled only without -SkipBuild) and its cargo target folder. Default: $env:LARP_MEGA_SRC.
  [string]$Src = "",
  [string]$Target = "",
  # Reuse the kit's shield.exe (or larp.exe) and shader-replace\ (checked by SHA-256) instead of compiling.
  [switch]$SkipBuild,
  # Where to write payload.zip, MANIFEST.json and SHA256SUMS. Default: src-tauri\resources\larp
  [string]$OutDir = ""
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tpl = Join-Path $PSScriptRoot 'larp-payload'
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$Latin1 = [Text.Encoding]::GetEncoding(28591)
$Utf8 = New-Object Text.UTF8Encoding $false

# The first line of BUILD.txt: the launcher (larp.rs DIST_LINE_PREFIX) and the kit (duke.ps1
# Test-NativeFolder) know a ShieldSix root by it.
$DistPrefix = 'ShieldSix LARP '

if (Get-Process shield, larp, vodka -ErrorAction SilentlyContinue) { throw 'the game (shield.exe or larp.exe) is running: close it first.' }

if (-not $Fonte) {
  $kit = if ($env:DUKE_KIT_DIR) { $env:DUKE_KIT_DIR } else { Join-Path (Split-Path -Parent $root) 'Larp\DUKE-LARP-XESS' }
  # one folder per stage, named by the release it carries (etapa-U-v1.3.1, etapa-V-0.7.7); backups
  # (etapa-U-v1.3.1.bak-052a) and other releases of the same letter (etapa-Z-v1.3.1-rc.4) do not match
  $stageRe = '^etapa-' + [regex]::Escape($Etapa) + '-v?\d+(\.\d+)+$'
  $cands = @(Get-ChildItem -LiteralPath (Join-Path $kit 'Fonte') -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -match $stageRe })
  if ($cands.Count -eq 0) { throw "no Fonte\etapa-$Etapa-<version> folder in $kit." }
  if ($cands.Count -gt 1) { throw "more than one Fonte folder for stage ${Etapa}: $(($cands | ForEach-Object Name) -join ', '); pass -Fonte." }
  $Fonte = $cands[0].FullName
}
$Fonte = (Resolve-Path -LiteralPath $Fonte).ProviderPath.TrimEnd('\')
$manifestFile = Join-Path $Fonte 'BUILD-NATIVA.json'
if (-not (Test-Path -LiteralPath $manifestFile)) { throw "no BUILD-NATIVA.json in $Fonte" }
$bn = Get-Content -LiteralPath $manifestFile -Raw -Encoding UTF8 | ConvertFrom-Json
$wantSha = "$($bn.sha256)".ToUpperInvariant()
if ($wantSha -notmatch '^[0-9A-F]{64}$') { throw 'BUILD-NATIVA.json has no sha256.' }
$buildId = if ("$($bn.version)".Trim() -match '^(\S+)') { $Matches[1] } else { throw 'BUILD-NATIVA.json has no version.' }
# forBuild: the official package the build goes into (runtime layout, BUILD.txt gate); every stage,
# V included, names a LarpCity release there (duke.ps1 Get-NativeRelease and the launcher read it so)
$release = if ("$($bn.forBuild)" -match 'LarpCity\s+(v\S+)') { $Matches[1] } else { throw 'BUILD-NATIVA.json forBuild names no LarpCity release.' }
$commit = "$($bn.upstreamCommit)"
if ($commit -notmatch '^[0-9a-f]{40}$') { throw 'BUILD-NATIVA.json has no upstreamCommit.' }
# The GPL source the build is made from: LarpCity (U, Z) unless the manifest names another base (V: VODKA).
$upName = if ("$($bn.upstreamName)") { "$($bn.upstreamName)" } else { 'LarpCity' }
$upRepo = if ("$($bn.upstreamRepo)") { "$($bn.upstreamRepo)" -replace '^https?://', '' } else { 'github.com/larpcity/larp' }
$upTag = if ("$($bn.upstreamTag)") { "$($bn.upstreamTag)" } else { $release }
$isLarpCity = $upName -eq 'LarpCity'
$isV = "$($bn.stage)" -eq 'V'
if ($isV -and $isLarpCity) { throw 'BUILD-NATIVA.json of stage V names no upstreamName (its base is not LarpCity).' }
$folderName = Split-Path -Leaf $Fonte
Write-Host "Build: $buildId (stage $($bn.stage), $folderName) over $upName $upTag, for LarpCity $release folders, sha256 $wantSha"

function Get-Sha([string]$p) { (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToUpperInvariant() }

# ------------------------------------------------------------------ 1. shield.exe

$exeSrc = $null
$packSrc = $null
if ($SkipBuild) {
  # the kit's copy: shield.exe from 0.6.2 on, larp.exe in the builds made before
  $exeSrc = Join-Path $Fonte 'shield.exe'
  if (-not (Test-Path -LiteralPath $exeSrc)) { $exeSrc = Join-Path $Fonte 'larp.exe' }
  $packSrc = Join-Path $Fonte 'shader-replace'
} else {
  # each stage is built from its own branch: Z from mega, U from lane-U, V from lane-V
  # (BUILD-NATIVA.json lotU.branch, lotV.branch or branch)
  $wantBranch = if ($bn.lotU -and "$($bn.lotU.branch)") { "$($bn.lotU.branch)" }
    elseif ($bn.lotV -and "$($bn.lotV.branch)") { "$($bn.lotV.branch)" }
    elseif ("$($bn.branch)") { "$($bn.branch)" }
    elseif ("$($bn.stage)" -eq 'U') { 'lane-U' } elseif ($isV) { 'lane-V' } else { 'mega' }
  if (-not $Src) { $Src = $env:LARP_MEGA_SRC }
  if (-not $Src) { throw "pass -Src <the source tree, branch $wantBranch> (or set LARP_MEGA_SRC)." }
  if (-not $Target) { $Target = Join-Path (Split-Path -Parent $Src) 'target' }
  $Src = (Resolve-Path -LiteralPath $Src).ProviderPath.TrimEnd('\')
  $branch = (& git -C $Src branch --show-current).Trim()
  if ($branch -ne $wantBranch) { throw "$Src is on branch '$branch', not $wantBranch." }
  $dirty = @(& git -C $Src status --porcelain)
  if ($dirty.Count) { throw "$Src has uncommitted changes ($($dirty.Count)): the payload is built from a clean checkout only." }
  if ($isV) {
    # NOTA-EOL.txt: on this base the texture cache identity is the bytes of bcpack\bcpack.rs
    # (include_bytes! in bcpack.rs), kept in LF by crates\larp-formats\.gitattributes.
    $bcFile = Join-Path $Src 'crates\larp-formats\src\bcpack\bcpack.rs'
    if (-not (Test-Path -LiteralPath $bcFile)) { throw "no crates\larp-formats\src\bcpack\bcpack.rs in ${Src}: not the lane-V tree. Not built." }
    $bc = [IO.File]::ReadAllBytes($bcFile)
    if ([Array]::IndexOf($bc, [byte]13) -ge 0) { throw 'crates\larp-formats\src\bcpack\bcpack.rs has CR bytes: the texture cache would be emptied (Fonte\NOTA-EOL.txt). Not built.' }
    # the base tag is the commit the manifest names, and changes.diff is the diff over it
    $tagCommit = (& git -C $Src rev-parse --verify --quiet "$upTag^{commit}")
    if ("$tagCommit".Trim() -ne $commit) { throw "tag $upTag in $Src is '$("$tagCommit".Trim())', not upstreamCommit $commit." }
    $diffNow = Join-Path ([IO.Path]::GetTempPath()) ('shieldsix-changes-' + [guid]::NewGuid().ToString('N').Substring(0, 8) + '.diff')
    try {
      & git -C $Src diff --full-index --binary --no-color --no-ext-diff $commit HEAD "--output=$diffNow"
      if ($LASTEXITCODE -ne 0) { throw "git diff $upTag..HEAD failed ($LASTEXITCODE)." }
      $fonteDiff = Join-Path $Fonte 'changes.diff'
      if (-not (Test-Path -LiteralPath $fonteDiff)) { throw "no changes.diff in ${Fonte}: make it with git diff --full-index --binary $upTag HEAD." }
      if ((Get-Sha $diffNow) -ne (Get-Sha $fonteDiff)) { throw "Fonte\changes.diff is not git diff --full-index --binary $upTag HEAD of ${Src}: make it again. Not built." }
    } finally { Remove-Item -LiteralPath $diffNow -Force -ErrorAction SilentlyContinue }
  } else {
    # NOTA-CRLF.txt: the texture cache identity includes bcpack.rs's bytes; the official exe has it in CRLF.
    $bc = [IO.File]::ReadAllBytes((Join-Path $Src 'crates\larp-formats\src\bcpack.rs'))
    if ([Array]::IndexOf($bc, [byte]13) -lt 0) { throw 'crates\larp-formats\src\bcpack.rs is in LF: the texture cache would be emptied (Fonte\NOTA-CRLF.txt). Not built.' }
  }
  Get-ChildItem env: | Where-Object { $_.Name -like 'LARP_*' -or $_.Name -in 'VODKA_BUILD_ID', 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS', 'CARGO_BUILD_RUSTFLAGS' } | ForEach-Object { Remove-Item "env:$($_.Name)" }
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
  $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
  $flags = @("--remap-path-prefix=$cargoHome=/cargo", "--remap-path-prefix=$rustupHome=/rustup", "--remap-path-prefix=$Src=/larp", '-Clink-arg=/PDBALTPATH:%_PDB%')
  if ("$($bn.cpuLevel)") { $flags += "-Ctarget-cpu=$($bn.cpuLevel)" }
  $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
  $env:CARGO_TARGET_DIR = $Target
  $env:CARGO_BUILD_JOBS = '6'
  $env:CARGO_INCREMENTAL = '0'
  $env:LARP_BUILD = $buildId
  $env:LARP_COMMIT = $commit.Substring(0, 12)
  # the V base reads its build id from VODKA_BUILD_ID (never "dev": the pipeline journal is per build)
  $env:VODKA_BUILD_ID = $buildId
  Write-Host "cargo build --release -p larp --locked (LARP_BUILD=$buildId, VODKA_BUILD_ID=$buildId, LARP_COMMIT=$($env:LARP_COMMIT))..."
  $previousIcon = $env:SHIELDSIX_WINDOW_ICON
  $env:SHIELDSIX_WINDOW_ICON = Join-Path $PSScriptRoot '..\src-tauri\icons\icon.ico'
  Push-Location $Src
  try {
    $ErrorActionPreference = 'Continue'
    & cargo build --release -p larp --locked
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
  } finally {
    Pop-Location
    $env:SHIELDSIX_WINDOW_ICON = $previousIcon
  }
  if ($code -ne 0) { throw "cargo build failed ($code)." }
  # V makes shield.exe ([[bin]] shield); U (lane-U) and Z (mega) still make larp.exe
  $exeSrc = Join-Path $Target 'release\shield.exe'
  if (-not (Test-Path -LiteralPath $exeSrc)) { $exeSrc = Join-Path $Target 'release\larp.exe' }
  foreach ($c in @((Join-Path $Target 'release\shader-replace'), (Join-Path $Target 'shader-replace'))) {
    if (Test-Path -LiteralPath $c) { $packSrc = $c; break }
  }
  if (-not $packSrc) {
    # V: the pack of an earlier base would pass its own sha256 list and ship with the wrong exe
    if ($isV) { throw "no shader-replace in ${Target} (apps\larp\build.rs makes it when dxc is found): the build's own pack is needed. Nothing was written." }
    $packSrc = Join-Path $Fonte 'shader-replace'; Write-Warning "no shader-replace in ${Target}: the kit's pack is taken (checked below)."
  }
}
if (-not (Test-Path -LiteralPath $exeSrc)) { throw "no shield.exe nor larp.exe at $exeSrc" }
$gotSha = Get-Sha $exeSrc
$accepted = @($wantSha) + @($bn.acceptedSha256 | Where-Object { "$_" } | ForEach-Object { "$_".ToUpperInvariant() })
if ($accepted -notcontains $gotSha) { throw "shield.exe is $gotSha, not the build BUILD-NATIVA.json names ($wantSha). Nothing was written." }
Write-Host "shield.exe: $gotSha (the manifest's)"

# ------------------------------------------------------------------ 2. shader-replace

$sumFile = Join-Path $Fonte 'shader-replace.sha256.txt'
$packSums = @{}
if (Test-Path -LiteralPath $sumFile) {
  foreach ($l in Get-Content -LiteralPath $sumFile) {
    if ($l -match '^([0-9A-Fa-f]{64})\s+\*?(.+)$') { $packSums[($Matches[2].Trim() -replace '/', '\').ToLowerInvariant()] = $Matches[1].ToUpperInvariant() }
  }
}
if ($packSums.Count -eq 0) { throw "no shader-replace.sha256.txt in ${Fonte}: the pack cannot be checked." }
$srcForLic = if ($Src) { $Src } elseif ($env:LARP_MEGA_SRC) { $env:LARP_MEGA_SRC } else { throw 'the licences come from the source tree: pass -Src (or set LARP_MEGA_SRC).' }
# Shaders the engine retired (crates\larp-gpu\src\retired_shaders.rs, the V base): left out of the pack,
# with the same reading as that base's scripts\build-release.ps1 (fails closed when the format changes).
$retired = @()
$retiredRs = Join-Path $srcForLic 'crates\larp-gpu\src\retired_shaders.rs'
if (Test-Path -LiteralPath $retiredRs) {
  $retiredText = Get-Content -Raw -LiteralPath $retiredRs
  $retiredBlocks = [regex]::Matches(($retiredText -replace '(?m)//.*$', ''), '(?ms)^[ \t]*const RETIRED:\s*&\[&str\]\s*=\s*&\[(.*?)\];')
  if ($retiredBlocks.Count -ne 1) { throw 'expected one RETIRED shader list in retired_shaders.rs.' }
  $retiredBlock = $retiredBlocks[0].Groups[1].Value.Trim() -replace ',$', ''
  $retired = @(foreach ($entry in $retiredBlock.Split(',')) {
    if ($entry.Trim() -cnotmatch '^"([0-9a-f]{16}\.(?:compute|pixel|vertex|mesh))"$') { throw "invalid or empty RETIRED shader entry in retired_shaders.rs: '$entry'." }
    $Matches[1]
  })
} elseif ($isV) { throw "no crates\larp-gpu\src\retired_shaders.rs in ${srcForLic}: the retired shaders cannot be left out." }
# a pack file is retired when its name is <hash>.<stage> plus an extension (.dxil, .views, .interface ...)
function Test-Retired([string]$name) {
  $n = $name.ToLowerInvariant()
  foreach ($r in $retired) { if ($n.StartsWith("$r.")) { return $true } }
  $false
}
$packSrc = (Resolve-Path -LiteralPath $packSrc).ProviderPath.TrimEnd('\')
$packFiles = @(Get-ChildItem -LiteralPath $packSrc -File -Recurse | Where-Object { $_.FullName -notmatch 'RETIRED' -and -not (Test-Retired $_.Name) } | Sort-Object FullName)
foreach ($f in $packFiles) {
  $rel = 'shader-replace\' + $f.FullName.Substring($packSrc.Length + 1)
  $want = $packSums[$rel.ToLowerInvariant()]
  if (-not $want) { throw "$rel is not in shader-replace.sha256.txt." }
  if ((Get-Sha $f.FullName) -ne $want) { throw "$rel differs from shader-replace.sha256.txt." }
}
$listed = @($packSums.Keys | Where-Object { $_ -notmatch 'retired' -and -not (Test-Retired (Split-Path -Leaf $_)) })
if ($listed.Count -ne $packFiles.Count) { throw "shader-replace has $($packFiles.Count) files, shader-replace.sha256.txt lists $($listed.Count)." }
Write-Host "shader-replace: $($packFiles.Count) files, each as shader-replace.sha256.txt names"

# ------------------------------------------------------------------ 3. stage

$work = Join-Path ([IO.Path]::GetTempPath()) ('shieldsix-payload-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$stage = Join-Path $work 'payload'
$null = New-Item -ItemType Directory -Force -Path (Join-Path $stage 'bin')
try {
  Copy-Item -LiteralPath $exeSrc -Destination (Join-Path $stage 'bin\shield.exe')
  foreach ($f in $packFiles) {
    $to = Join-Path $stage ('bin\shader-replace\' + $f.FullName.Substring($packSrc.Length + 1))
    $null = New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to)
    Copy-Item -LiteralPath $f.FullName -Destination $to
  }
  Copy-Item -LiteralPath (Join-Path $tpl 'launch.ps1') -Destination (Join-Path $stage 'bin\launch.ps1')
  Copy-Item -LiteralPath (Join-Path $tpl 'configure.ps1') -Destination (Join-Path $stage 'bin\configure.ps1')
  foreach ($n in 'series-s.cmd', 'series-x.cmd', 'configure.cmd', 'options.ini') { Copy-Item -LiteralPath (Join-Path $tpl $n) -Destination (Join-Path $stage $n) }

  $upUrl = "https://$upRepo"
  if ($isLarpCity) {
    $line = "$DistPrefix$release - Windows (build $buildId, own distribution, not an official LarpCity build)"
    $buildTxt = @(
      $line,
      "ShieldSix build $buildId, stage $($bn.stage): LarpCity $release (github.com/larpcity/larp, commit $commit) with the ShieldSix changes (source\changes.diff).",
      "shield.exe SHA-256: $gotSha",
      "CPU: $(if ("$($bn.cpuLevel)") { "$($bn.cpuLevel) (AVX2, BMI2, FMA)" } else { 'any x86-64' })",
      'Official LarpCity builds come only from https://github.com/larpcity/larp/releases. This is not one of them.'
    ) -join "`r`n"
  } else {
    # the first line keeps the gate (DistPrefix + the LarpCity release of the folder layout) and names no project
    $line = "$DistPrefix$release - Windows (build $buildId, own distribution, not an official upstream build)"
    $buildTxt = @(
      $line,
      "ShieldSix build $buildId, stage $($bn.stage): $upName $upTag ($upRepo, commit $commit, GPL-3.0-or-later; a fork of LARP, github.com/larpcity/larp) with the ShieldSix changes (source\changes.diff).",
      "shield.exe SHA-256: $gotSha",
      "CPU: $(if ("$($bn.cpuLevel)") { "$($bn.cpuLevel) (AVX2, BMI2, FMA)" } else { 'any x86-64' })",
      "Official $upName builds come only from $upUrl/releases, official LarpCity builds only from https://github.com/larpcity/larp/releases. This is neither."
    ) -join "`r`n"
  }
  [IO.File]::WriteAllText((Join-Path $stage 'BUILD.txt'), "$buildTxt`r`n", $Utf8)

  # licences: required ones throw when missing, optional ones go in when the tree (or the kit) has them
  $lic = Join-Path $stage 'LICENSES'
  $null = New-Item -ItemType Directory -Force -Path $lic
  $licMap = [ordered]@{
    'GPL-3.0.txt' = @((Join-Path $srcForLic 'LICENSE'))
    'D3D12MA-LICENSE.txt' = @((Join-Path $srcForLic 'crates\larp-gpu\d3d12ma\LICENSE.txt'))
    'NVIDIA-NIS-LICENSE.txt' = @((Join-Path $srcForLic 'crates\larp-gpu\src\nis\LICENSE.txt'))
    'libopus-1.5.2-COPYING.txt' = @((Join-Path $Fonte 'licencas\libopus-1.5.2-COPYING.txt'), (Join-Path $srcForLic 'third-party\opus-1.5.2\COPYING'))
    'libdeflate-1.27-COPYING.txt' = @((Join-Path $Fonte 'licencas\libdeflate-1.27-COPYING.txt'), (Join-Path $srcForLic 'third-party\libdeflate-1.27\COPYING'))
  }
  # NIS shaders: only in the LarpCity-based trees (U, Z); the V base has none
  $licOptional = @('NVIDIA-NIS-LICENSE.txt')
  if ($isV) {
    # the V base's own release ships these two beside the D3D12MA licence (scripts\build-release.ps1)
    $licMap['D3D12MA-NOTICES.txt'] = @((Join-Path $srcForLic 'crates\larp-gpu\d3d12ma\NOTICES.txt'))
    $licMap['VI-Ultrawide-CREDITS.txt'] = @((Join-Path $srcForLic 'crates\larp-ultrawide\CREDITS.txt'))
  }
  $licDone = New-Object Collections.Generic.List[string]
  foreach ($k in $licMap.Keys) {
    $from = @($licMap[$k] | Where-Object { Test-Path -LiteralPath $_ }) | Select-Object -First 1
    if (-not $from) {
      if ($licOptional -contains $k) { continue }
      throw "licence $k not found (looked in $($licMap[$k] -join ', '))."
    }
    Copy-Item -LiteralPath $from -Destination (Join-Path $lic $k)
    $licDone.Add($k)
  }
  $hasNis = $licDone.Contains('NVIDIA-NIS-LICENSE.txt')
  # AMD FidelityFX RCAS and CAS (MIT, 0.5.1 lot l057-rcas): only in a tree that carries their headers
  $amdLic = @((Join-Path $srcForLic 'crates\larp-gpu\src\ffx_sharpen\LICENSE.txt'), (Join-Path $Fonte 'licencas\AMD-FidelityFX-CAS-FSR1-LICENSE.txt')) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
  if ($amdLic) { Copy-Item -LiteralPath $amdLic -Destination (Join-Path $lic 'AMD-FidelityFX-LICENSE.txt') }

  # source offer: the changes over the upstream tag travel with the build
  $srcDir = Join-Path $stage 'source'
  $null = New-Item -ItemType Directory -Force -Path $srcDir
  foreach ($n in 'changes.diff', 'NOTA-CRLF.txt', 'NOTA-EOL.txt', 'shader-replace.json') {
    $p = Join-Path $Fonte $n
    if (Test-Path -LiteralPath $p) { Copy-Item -LiteralPath $p -Destination (Join-Path $srcDir $n) }
    elseif ($n -eq 'changes.diff') { throw "no changes.diff in ${Fonte}: the build is not shipped without its source." }
  }
  # What the build is and how it was made, from BUILD-NATIVA.json: only the public fields (the full
  # manifest carries notes of the build machine and stays with the kit).
  $info = [ordered]@{}
  foreach ($k in 'stage', 'title', 'version', 'forBuild', 'sha256', 'bytes', 'upstreamName', 'upstreamRepo', 'upstreamTag', 'upstreamCommit', 'buildCommand', 'toolchain', 'tests', 'warnings', 'cpuLevel', 'requiresCpu', 'needs', 'switches', 'defaultChanges', 'credits', 'license', 'shaderCache') {
    if ($bn.PSObject.Properties[$k]) { $info[$k] = $bn.$k }
  }
  [IO.File]::WriteAllText((Join-Path $srcDir 'BUILD-INFO.json'), ($info | ConvertTo-Json -Depth 8), $Utf8)
  if ($isLarpCity) {
    $upLine = "Upstream: LarpCity $release, https://github.com/larpcity/larp, tag $release, commit $commit (GPL-3.0-or-later)."
    $eolLine = 'crates\larp-formats\src\bcpack.rs must stay in CRLF (source\NOTA-CRLF.txt).'
  } else {
    $upLine = "Upstream: $upName $upTag, $upUrl, tag $upTag, commit $commit (GPL-3.0-or-later; a fork of LARP, https://github.com/larpcity/larp)."
    $eolLine = 'crates\larp-formats\src\bcpack\bcpack.rs must stay in LF, as its .gitattributes keeps it (source\NOTA-EOL.txt).'
  }
  $sourceTxt = @(
    "Source of the ShieldSix build of LARP ($buildId)",
    '',
    $upLine,
    'Changes: source\changes.diff in this folder is the complete set of changes over that commit',
    '(git diff --full-index --binary). Apply it on a checkout of the tag: git apply source\changes.diff.',
    $eolLine,
    "Build: $($bn.buildCommand)",
    "Toolchain: $($bn.toolchain)",
    '',
    'The same source is published with every ShieldSix release (the release page lists it). For three years',
    'from a release, the source of that release is also given on request through the ShieldSix issue tracker.'
  ) -join "`r`n"
  [IO.File]::WriteAllText((Join-Path $stage 'SOURCE.txt'), "$sourceTxt`r`n", $Utf8)
  if ($isLarpCity) {
    $noticeHead = @(
      "bin\shield.exe is a modified version of LARP (LarpCity $release, https://github.com/larpcity/larp),",
      'licensed GPL-3.0-or-later. It was modified by the ShieldSix project: XeSS-SR, XeSS-FG and XeLL in the',
      'layer, HUD-less frame generation, stability and shader-translation fixes taken from VODKA, Clancy, larp-amd',
      'and LarpCity pull requests (each one credited in source\BUILD-INFO.json, "credits").',
      'It is NOT an official LarpCity build and LarpCity does not support it.'
    )
    $bundled = @(
      'Bundled third-party code inside shield.exe: libopus 1.5.2 (BSD-3-Clause), libdeflate 1.27 (MIT),',
      "D3D12 Memory Allocator (MIT)$(if ($hasNis) { ', NVIDIA Image Scaling shaders (MIT)' })$(if ($amdLic) { ', AMD FidelityFX RCAS and CAS shaders (MIT)' }). Their notices are in LICENSES\."
    )
  } else {
    $noticeHead = @(
      "bin\shield.exe is a modified version of $upName $upTag ($upUrl), a fork of LARP",
      '(LarpCity, https://github.com/larpcity/larp), licensed GPL-3.0-or-later. It was modified by the ShieldSix',
      'project: fixes and options carried over from the earlier ShieldSix builds (each one credited in',
      'source\BUILD-INFO.json, "credits"), the full set in source\changes.diff.',
      "It is NOT an official $upName or LarpCity build and neither project supports it."
    )
    $bundled = @(
      'Bundled third-party code inside shield.exe: libopus 1.5.2 (BSD-3-Clause), libdeflate 1.27 (MIT),',
      "D3D12 Memory Allocator (MIT, with its notices), VI-Ultrawide (credits)$(if ($hasNis) { ', NVIDIA Image Scaling shaders (MIT)' })$(if ($amdLic) { ', AMD FidelityFX RCAS and CAS shaders (MIT)' }).",
      'Their notices are in LICENSES\.'
    )
  }
  $notice = @(
    'NOTICE',
    ''
  ) + $noticeHead + @(
    '',
    'bin\launch.ps1 and bin\configure.ps1 are adapted from LarpCity v1.3.1 (GPL-3.0).',
    ''
  ) + $bundled + @(
    '',
    'Not in this package: the DLLs of Microsoft (Direct3D 12 Agility SDK), NVIDIA (DLSS, Streamline), AMD',
    '(FidelityFX), Intel (XeSS, XeLL) and the other runtimes. The ShieldSix launcher downloads each one from',
    "its publisher's own address after you agree, and checks its SHA-256 and signature before using it.",
    '',
    'Source: see SOURCE.txt.'
  )
  $notice = $notice -join "`r`n"
  [IO.File]::WriteAllText((Join-Path $stage 'NOTICE.txt'), "$notice`r`n", $Utf8)

  # ------------------------------------------------------------------ 4. owner-string scan

  $needles = New-Object Collections.Generic.List[string]
  foreach ($s in @($env:USERNAME, $env:COMPUTERNAME)) { if ($s -and $s.Length -ge 3) { $needles.Add($s) } }
  foreach ($s in @('larp-duke', 'OneDrive\', 'OneDrive/', 'Emuladores\', 'Emuladores/')) { $needles.Add($s) }
  if ($env:USERPROFILE) { $needles.Add($env:USERPROFILE); $needles.Add(($env:USERPROFILE -replace '\\', '/')) }
  $UsersPath = [regex]'(?i)[a-z]:(?:\\\\|\\|/)users(?:\\\\|\\|/)(?![<%{$\[])'
  # upstream fixtures' made-up folders (Latin-1 view of their UTF-8 bytes, as $text is read)
  # 'Users\a\': the engine's inject_watch.rs tests (overlay DLL paths of a made-up user "a")
  # stage V (the zip-logs and log header ported whole into its diff): the redaction tests of
  # ziplogs.rs (Example Name, Example, <user> in JSON, T-e-acute-st-user, Bob, Alice, a bare "C:\Users\" at the end of an
  # input) and header.rs (Somebody)
  $FixtureUsers = @('Users\someone\', 'Users\\someone\\', ('Users\' + $Latin1.GetString($Utf8.GetBytes([string]([char]0x5F20) + [char]0x4F1F)) + '\'), 'Users\a\',
    'Users\Somebody\', 'Users\Example Name', 'Users\\Example\\', ('Users/' + $Latin1.GetString($Utf8.GetBytes('T' + [string]([char]0x00E9) + 'st-user')) + '\'), 'Users\Bob\', 'Users\Alice', 'C:\Users\";', 'Users\\<user>\\')
  $all = @(Get-ChildItem -LiteralPath $stage -File -Recurse | Sort-Object FullName)
  $bad = New-Object Collections.Generic.List[string]
  foreach ($f in $all) {
    $rel = $f.FullName.Substring($stage.Length + 1)
    $text = $Latin1.GetString([IO.File]::ReadAllBytes($f.FullName))
    foreach ($n in $needles) {
      # the user name is matched as written (case-sensitive) in binaries: game text like "NoneDriver" is not a path
      $cmp = if ($f.Extension -in '.exe', '.dxil', '.views', '.interface') { [StringComparison]::Ordinal } else { [StringComparison]::OrdinalIgnoreCase }
      if ($text.IndexOf($n, $cmp) -ge 0) { $bad.Add("$rel contains '$n'") }
      $n16 = $Latin1.GetString([Text.Encoding]::Unicode.GetBytes($n))
      if ($text.IndexOf($n16, $cmp) -ge 0) { $bad.Add("$rel contains '$n' (UTF-16)") }
    }
    # the source diff carries upstream test fixtures with made-up user folders (C:\Users\someone,
    # C:\Users\<a Chinese sample name>, settings share.rs tests; C:\Users\a, inject_watch.rs tests): those placeholders, and only those, are passed over;
    # the real user name, PC name and profile path above are still looked for everywhere
    $pathText = $text
    # case-insensitive: our own test fixtures write the placeholder as "Someone" too
    if ($f.Extension -eq '.diff') { foreach ($fx in $FixtureUsers) { $pathText = [regex]::Replace($pathText, [regex]::Escape($fx), '', 'IgnoreCase') } }
    if ($f.Extension -in '.txt', '.ps1', '.cmd', '.ini', '.json', '.diff' -and $UsersPath.IsMatch($pathText)) { $bad.Add("$rel has a user folder path") }
  }
  if ($bad.Count) {
    foreach ($b in $bad) { Write-Host "  REFUSED: $b" -ForegroundColor Red }
    throw "owner-string scan: $($bad.Count) finding(s); nothing was written."
  }
  Write-Host "Owner-string scan: OK ($($all.Count) files, ASCII and UTF-16LE)"

  # ------------------------------------------------------------------ 5. manifest and zip

  $seeds = @('options.ini')
  $files = foreach ($f in $all) {
    $rel = $f.FullName.Substring($stage.Length + 1)
    [ordered]@{ path = $rel; sha256 = (Get-Sha $f.FullName); bytes = $f.Length; seed = ($seeds -contains $rel) }
  }
  $requires = @($bn.requiresCpu | ForEach-Object { "$_" })
  $features = if ($bn.PSObject.Properties['features'] -and "$($bn.features)") { "$($bn.features)" } else { 'XeSS-SR + XeSS-FG + XeLL + HUD-less' }
  $manifest = [ordered]@{
    schema = 1
    what = 'ShieldSix build of LARP: the files the launcher lays out in the build folder beside it (<install>\game, from payload.zip). User data (data, cache, logs, game-dir.txt, options.ini, user.env, user.ps1) and the runtime DLLs are never in it.'
    buildLine = $line
    build = [ordered]@{
      id = $buildId; stage = "$($bn.stage)"; folder = $folderName; forBuild = "$($bn.forBuild)"; sha256 = $gotSha
      acceptedSha256 = @($accepted | Where-Object { $_ -ne $gotSha }); bytes = (Get-Item -LiteralPath $exeSrc).Length
      requiresCpu = $requires; cpuLevel = "$($bn.cpuLevel)"; features = $features
      upstream = $(if ($isLarpCity) { 'https://github.com/larpcity/larp' } else { $upUrl }); upstreamTag = $upTag; upstreamCommit = $commit
      replacesSha256 = "$($bn.replacesSha256)"
    }
    source = [ordered]@{ included = 'source\changes.diff'; offer = 'SOURCE.txt'; licence = 'GPL-3.0-or-later' }
    files = @($files)
  }
  $manifestJson = $manifest | ConvertTo-Json -Depth 6
  [IO.File]::WriteAllText((Join-Path $work 'MANIFEST.json'), $manifestJson, $Utf8)

  $zip = Join-Path $work 'payload.zip'
  $archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Create)
  try {
    foreach ($f in $all) {
      $rel = ($f.FullName.Substring($stage.Length + 1)) -replace '\\', '/'
      # a fixed time on every entry: the same files give the same zip (and the same SHA256SUMS)
      $e = $archive.CreateEntry($rel, [IO.Compression.CompressionLevel]::Optimal)
      $e.LastWriteTime = [DateTimeOffset]::new(2026, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
      $w = $e.Open()
      $r = [IO.File]::OpenRead($f.FullName)
      try { $r.CopyTo($w) } finally { $r.Dispose(); $w.Dispose() }
    }
  } finally { $archive.Dispose() }

  if (-not $OutDir) { $OutDir = Join-Path $root 'src-tauri\resources\larp' }
  $null = New-Item -ItemType Directory -Force -Path $OutDir
  $OutDir = (Resolve-Path -LiteralPath $OutDir).ProviderPath
  $zipSha = Get-Sha $zip
  $manSha = Get-Sha (Join-Path $work 'MANIFEST.json')
  foreach ($n in 'payload.zip', 'MANIFEST.json') {
    $dest = Join-Path $OutDir $n
    $tmp = "$dest.new"
    Copy-Item -LiteralPath (Join-Path $work $n) -Destination $tmp -Force
    Move-Item -LiteralPath $tmp -Destination $dest -Force
  }
  [IO.File]::WriteAllText((Join-Path $OutDir 'SHA256SUMS'), ("{0}  payload.zip`n{1}  MANIFEST.json`n" -f $zipSha.ToLowerInvariant(), $manSha.ToLowerInvariant()), (New-Object Text.ASCIIEncoding))
  if ((Get-Sha (Join-Path $OutDir 'payload.zip')) -ne $zipSha) { throw 'payload.zip copy differs.' }
  $mb = [math]::Round((Get-Item -LiteralPath (Join-Path $OutDir 'payload.zip')).Length / 1MB, 1)
  Write-Host "Payload: $OutDir\payload.zip ($mb MB, $($all.Count) files), sha256 $($zipSha.ToLowerInvariant())"
  [pscustomobject]@{ zip = (Join-Path $OutDir 'payload.zip'); sha256 = $zipSha; mb = $mb; files = $all.Count; build = $buildId; line = $line }
} finally {
  Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
