# Names the game's folder (the one holding game_scarlett_master.exe) in game-dir.txt, in this folder.
# The ShieldSix launcher does the same in its first-run steps; configure.cmd starts this by hand.
# Adapted from bin\configure.ps1 of LarpCity v1.3.1 (github.com/larpcity/larp, GPL-3.0).
#
#   configure.cmd                 asks for the folder
#   configure.cmd -GameDir D:\Games\Game
param([string]$GameDir)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $PSScriptRoot

if (-not $GameDir) { $GameDir = Read-Host 'Folder of the game (the one with game_scarlett_master.exe)' }
$GameDir = $GameDir.Trim().Trim('"')
if (-not (Test-Path -LiteralPath (Join-Path $GameDir 'game_scarlett_master.exe'))) {
    throw "no game_scarlett_master.exe in $GameDir"
}
$GameDir = (Resolve-Path -LiteralPath $GameDir).ProviderPath

$file = Join-Path $here 'game-dir.txt'
[IO.File]::WriteAllText($file, "$GameDir`r`n", (New-Object Text.UTF8Encoding $false))
Write-Host "game folder: $GameDir"
Write-Host 'now start the game from the ShieldSix launcher (or series-x.cmd / series-s.cmd)'
