# Takes the N2 screenshots (Dataview results, a base as table and cards, the start page and its edit mode, a query
# error) of the release build with the generated demo vault: dark and light English, and dark Russian.
# Usage: powershell -File scripts\screenshots-n2.ps1 [-Out docs\screenshots]
param(
  [string]$Exe = "$PSScriptRoot\..\src-tauri\target\release\Notora.exe",
  [string]$Out = "$PSScriptRoot\..\docs\screenshots"
)

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$shot = Join-Path $PSScriptRoot 'shot.ps1'

$scenes = [ordered]@{
  'n2-1-dataview'    = @('--open', '"Dataview demo.md"')
  'n2-2-base-table'  = @('--open', '"Projects/Projects.base"')
  'n2-3-base-cards'  = @('--open', '"Projects/Projects.base"', '--shot', 'cards')
  'n2-4-start'       = @()
  'n2-5-start-edit'  = @('--shot', 'start-edit')
  'n2-6-query-error' = @('--open', '"Query error.md"')
}
$variants = @(
  @{ name = 'dark';  extra = @('--theme', 'dark') },
  @{ name = 'light'; extra = @('--theme', 'light') },
  @{ name = 'ru';    extra = @('--theme', 'dark', '--lang', 'ru') }
)

foreach ($v in $variants) {
  foreach ($scene in $scenes.Keys) {
    $file = Join-Path $Out ("{0}-{1}.png" -f $scene, $v.name)
    $args = @('--demo') + @($scenes[$scene]) + @($v.extra)
    & $shot -Exe $Exe -Out $file -AppArgs $args -Wait 5 | Out-Null
    Write-Output $file
  }
}
