# Takes the documentation screenshots of the release build with the generated demo vault, in dark and light
# English and in dark Russian. Each picture shows only the Notora window (see shot.ps1).
# Usage: powershell -File scripts\screenshots.ps1 [-Out docs\screenshots]
param(
  [string]$Exe = "$PSScriptRoot\..\src-tauri\target\release\Notora.exe",
  [string]$Out = "$PSScriptRoot\..\docs\screenshots"
)

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$shot = Join-Path $PSScriptRoot 'shot.ps1'

$scenes = [ordered]@{
  '1-welcome'       = @()
  '2-main'          = @('--demo', '--open', 'Welcome.md', '--scroll', '500')
  '3-properties'    = @('--demo', '--open', 'Welcome.md')
  '4-more-menu'     = @('--demo', '--open', 'Welcome.md', '--shot', 'more-menu')
  '5-folder-menu'   = @('--demo', '--open', 'Welcome.md', '--shot', 'expand,folder-menu')
  '6-search'        = @('--demo', '--open', 'Welcome.md', '--search', 'notora')
  '7-settings'      = @('--demo', '--open', 'Welcome.md', '--settings', 'editor')
}
$variants = @(
  @{ name = 'dark';  extra = @('--theme', 'dark') },
  @{ name = 'light'; extra = @('--theme', 'light') },
  @{ name = 'ru';    extra = @('--theme', 'dark', '--lang', 'ru') }
)

foreach ($v in $variants) {
  foreach ($scene in $scenes.Keys) {
    $file = Join-Path $Out ("{0}-{1}.png" -f $scene, $v.name)
    $args = @($scenes[$scene]) + @($v.extra)
    & $shot -Exe $Exe -Out $file -AppArgs $args -Wait 4 | Out-Null
    Write-Output $file
  }
}
