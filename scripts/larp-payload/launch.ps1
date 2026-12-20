# ShieldSix build of LARP: starts the game with the program in this folder, in its window, and waits
# for it to end. The ShieldSix launcher starts it (Jogar); series-x.cmd and series-s.cmd do the same by
# hand (series-s.cmd passes -SeriesS). -Intro keeps the game's intro video. -NoMods starts this one run
# without mods (LARP_NO_MODS=1, set after user.env and user.ps1 so neither turns them back on).
#
# Adapted from bin\launch.ps1 of LarpCity v1.3.1 (github.com/larpcity/larp, GPL-3.0): same switches,
# same files and the same LARP_ variables, so the launcher, the kit (medir.ps1) and the options
# screen work the same way. Changes: the build line names the ShieldSix build, and a folder whose path
# has [ or ] is started through .NET (Start-Process reads such paths as wildcards).
#
# The game's folder is read from game-dir.txt (the launcher or configure.cmd writes it), the frame-rate
# cap and the stream budget from options.ini, both in this folder, at each launch. The shader cache, the
# game's saves and settings, and the log stay here too: cache\, data\, logs\play.log (written anew at
# each launch). user.env and user.ps1 beside options.ini are read last (no update replaces them).
param([switch]$Intro, [switch]$SeriesS, [switch]$NoMods)
$ErrorActionPreference = 'Stop'
$bin = $PSScriptRoot
$here = Split-Path -Parent $bin

$gameFile = Join-Path $here 'game-dir.txt'
if (-not (Test-Path -LiteralPath $gameFile)) { throw 'no game-dir.txt: pick the game folder in the ShieldSix launcher (or run configure.cmd) first' }
$gameDir = (Get-Content -LiteralPath $gameFile -TotalCount 1 -Encoding UTF8).Trim().Trim('"')
$title = Join-Path $gameDir 'game_scarlett_master.exe'
if (-not (Test-Path -LiteralPath $title)) { throw "no game at ${title}: pick the game folder again in the ShieldSix launcher (or run configure.cmd)" }

# options.ini: `key = value` lines, `;` starts a comment. A key left out keeps the value below.
$ini = Join-Path $here 'options.ini'
$opt = @{ frame_rate = '60'; stream_budget = 'default' }
if (Test-Path -LiteralPath $ini) {
    foreach ($line in Get-Content -LiteralPath $ini) {
        $t = ($line -replace '[;#].*$', '').Trim()
        if (-not $t) { continue }
        $k, $v = $t -split '=', 2 | ForEach-Object { $_.Trim().ToLowerInvariant() }
        # A key this version does not know is skipped, not fatal.
        if ($null -eq $v -or -not $opt.ContainsKey($k)) { Write-Warning "${ini}: skipped, not an option of this version: $line"; continue }
        $opt[$k] = $v
    }
}
if ($opt['frame_rate'] -notin '30', '40', '60', '120', '240') {
    throw "${ini}: frame_rate is 30, 40, 60, 120 or 240, not $($opt['frame_rate'])"
}
if ($opt['stream_budget'] -notmatch '^(default|[1-9][0-9]{0,6})$') {
    throw "${ini}: stream_budget is default or a number of MB (as 2000), not $($opt['stream_budget'])"
}

# Only these switches: none taken over from the shell this is started in.
Get-ChildItem env:LARP_* | ForEach-Object { Remove-Item "env:$($_.Name)" }
$env:LARP_CACHE_DIR = Join-Path $here 'cache'
$env:LARP_DATA_DIR = Join-Path $here 'data'
$env:LARP_FRAME_RATE = $opt['frame_rate']
$env:LARP_DLSS_PATH = Join-Path $bin 'dlss'
$env:LARP_FSR_PATH = Join-Path $bin 'fsr'
$env:LARP_DS_TRIGGERS = '1'
$env:LARP_PROMPTS = 'auto'
$env:LARP_TRAINER = '1'
# The threads that prepare the frame's drawing work go above normal only while the game waits for them
# (stage V reads it, others ignore it). A line in user.env, read below, still wins.
$env:LARP_THIN_PRIORITY = 'adaptive'
# When frames fall behind, the game may ask for more texture mips per frame (stage V reads it), so a
# fast drive does not stay blurry until the car slows down. A line in user.env still wins.
$env:LARP_ADAPTIVE_MIP_LIMITS = '1'

# The profile's frame generation choice from the game menu's file (data\7952987A\menu_style.ini), passed
# in so many words: the build reads only mfg_unlocker = 1 and fg_backend = streamline from it, so a 0
# or ngx there would leave an MFG Unlocker or Streamline found in bin\ to be taken up by itself.
# LARP_MFG_UNLOCKER is only ever '0' here (off), never a path: every engine of the payload reads 0 as
# off, and with it off no DLSS INT8 frame generation is put in its place. Mods: the engine looks in
# bin\mods and in the folder's own mods\ itself, so no LARP_MODS_DIR is passed.
$menuFile = Join-Path $env:LARP_DATA_DIR '7952987A\menu_style.ini'
if (Test-Path -LiteralPath $menuFile -PathType Leaf) {
    $menu = @{}
    foreach ($line in Get-Content -LiteralPath $menuFile) {
        $t = ($line -replace '[;#].*$', '').Trim()
        if ($t -match '^([A-Za-z0-9_]+)\s*=\s*(.*)$') { $menu[$Matches[1].ToLowerInvariant()] = $Matches[2].Trim().ToLowerInvariant() }
    }
    if ($menu['mfg_unlocker'] -eq '0') { $env:LARP_MFG_UNLOCKER = '0' }
    if ($menu['fg_backend'] -eq 'ngx') { $env:LARP_FG_BACKEND = 'ngx' }
}

# DLSS model preset: none asked here, the build picks its own. A preset picked in the launcher's start
# options (or in user.env, read below) is passed as picked.

$logs = Join-Path $here 'logs'
foreach ($d in $env:LARP_CACHE_DIR, $env:LARP_DATA_DIR, $logs) { if (-not (Test-Path -LiteralPath $d)) { New-Item -ItemType Directory -Force -Path $d | Out-Null } }
$log = Join-Path $logs 'play.log'
Set-Location -LiteralPath $here

# Your own settings: user.env (NAME=value lines, nothing in them is run) and user.ps1 beside options.ini.
# The ShieldSix update never writes them. A mistake in them is reported and the game starts all the same.
$userEnv = Join-Path $here 'user.env'
if (Test-Path -LiteralPath $userEnv -PathType Leaf) {
    Write-Host "user.env: $userEnv"
    try {
        foreach ($userLine in Get-Content -LiteralPath $userEnv) {
            $userText = $userLine.Trim()
            if (-not $userText -or $userText -match '^[#;]') { continue }
            if ($userText -notmatch '^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$') {
                Write-Warning "user.env: skipped, not NAME=value: $userLine"
                continue
            }
            $userName = $Matches[1]
            $userValue = $Matches[2]
            if ($userValue -match '^"(.*)"$' -or $userValue -match "^'(.*)'$") { $userValue = $Matches[1] }
            if ($userValue) { Set-Item -LiteralPath "env:$userName" -Value $userValue }
            elseif (Test-Path -LiteralPath "env:$userName") { Remove-Item -LiteralPath "env:$userName" }
        }
    } catch {
        Write-Warning "user.env: $($_.Exception.Message) The game starts all the same."
    }
}
$userPs1 = Join-Path $here 'user.ps1'
if (Test-Path -LiteralPath $userPs1 -PathType Leaf) {
    Write-Host "user.ps1: $userPs1"
    try {
        . $userPs1
    } catch {
        Write-Warning "user.ps1, line $($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message) The game starts all the same."
    }
    $ErrorActionPreference = 'Stop'
    Set-Location -LiteralPath $here
}

if ($NoMods) { $env:LARP_NO_MODS = '1'; Write-Host 'mods: off for this run (-NoMods)' }

$args_ = @('run', "`"$title`"", '--execute')
if ($SeriesS) { $args_ += @('--console', 'series-s') }
if ($opt['stream_budget'] -ne 'default') { $args_ += @('--stream-budget', $opt['stream_budget']) }
$args_ += '--'
if (-not $Intro) { $args_ += '-skipToIIS' }
$buildFile = Join-Path $here 'BUILD.txt'
if (Test-Path -LiteralPath $buildFile) { Write-Host (Get-Content -LiteralPath $buildFile -TotalCount 1) }
Write-Host "game: $title, as an Xbox Series $(if ($SeriesS) { 'S' } else { 'X' })"
Write-Host "options.ini: $($opt['frame_rate']) frames a second, stream budget $($opt['stream_budget'])"
Write-Host "log:  $log"
$exe = Join-Path $bin 'shield.exe'
# until 0.6.1 the game was bin\larp.exe: a folder not yet updated still runs
if (-not (Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath (Join-Path $bin 'larp.exe'))) { $exe = Join-Path $bin 'larp.exe' }
if (-not [Management.Automation.WildcardPattern]::ContainsWildcardCharacters($here)) {
    $p = Start-Process -FilePath $exe -ArgumentList $args_ -NoNewWindow -PassThru -RedirectStandardOutput $log -RedirectStandardError "$log.err"
    $null = $p.Handle
    $p.WaitForExit()
} else {
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.Arguments = $args_ -join ' '
    $psi.WorkingDirectory = $here
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $p = [Diagnostics.Process]::Start($psi)
    $fo = [IO.File]::Create($log); $fe = [IO.File]::Create("$log.err")
    try {
        $t1 = $p.StandardOutput.BaseStream.CopyToAsync($fo)
        $t2 = $p.StandardError.BaseStream.CopyToAsync($fe)
        $p.WaitForExit()
        [Threading.Tasks.Task]::WaitAll(@($t1, $t2))
    } finally { $fo.Dispose(); $fe.Dispose() }
}
if (Test-Path -LiteralPath "$log.err") {
    Get-Content -LiteralPath "$log.err" | Add-Content -LiteralPath $log
    Remove-Item -LiteralPath "$log.err"
}
Write-Host "exit $($p.ExitCode)"
exit $p.ExitCode
