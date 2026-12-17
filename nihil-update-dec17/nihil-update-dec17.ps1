# nihil-update-dec17.ps1
# Writes the fixed nihil (typing "# " no longer crashes it; new "Trash note" tool) over
# the nihil project folder this update folder sits in, over the installed copy of
# nihil.exe, and adds "trash_note" to the File menu in your nihil settings file.
#
# Check (changes nothing):   & '<this folder>\nihil-update-dec17.ps1'
# Write everything:          & '<this folder>\nihil-update-dec17.ps1' -Apply
param([switch]$Apply)

$here = $PSScriptRoot
$root = Split-Path $here -Parent
$installed = Join-Path $env:LOCALAPPDATA 'Programs\nihil\nihil.exe'
$settings = Join-Path $env:APPDATA 'nihil\settings.toml'
$files = @(
    @{ Name = 'markdown.rs'; To = 'crates\nihil-core\src'; Hash = '786D7C793863EA95ABC9965E2A1372116A5B98DBFDAEE6E4606BEFB8412D9DC0' }
    @{ Name = 'actions.rs'; To = 'crates\nihil-core\src'; Hash = '535E775BCD5BD4A09530FB9DC87436132BA228C91B06458757670FA6DB95AEF2' }
    @{ Name = 'menus.rs'; To = 'crates\nihil-core\src'; Hash = '0C9DEE44236203B9596DB55E32F7C9208DCE45C4530904C933AC2FC8AA4A2BA5' }
    @{ Name = 'settings.rs'; To = 'crates\nihil-core\src'; Hash = 'F98217C830F5157BAD90A513256B0C5010E5F17F023552376890971B5D9918B2' }
    @{ Name = 'default_settings.toml'; To = 'crates\nihil-core\src'; Hash = '3ED493B578FAB0D876B8C1C575914B2CC363B9B95817DC79503240778B0FBB9E' }
    @{ Name = 'app.rs'; To = 'crates\nihil\src'; Hash = '538DCD978EB81BC3512EF32E8B843DAFC94FAF326A0FE8176FFF57D40892A9CE' }
    @{ Name = 'chrome.rs'; To = 'crates\nihil\src'; Hash = '40DE542F1F5B2FCD1C2B097F47A7D22DF6B9416D27DAD0AAE381CDE6FD52029E' }
    @{ Name = 'nihil.exe'; To = 'target\release'; Hash = 'E44D9DFB681DB8584BF4F0A062A1E77EF2003A2A1A531A8AE39BF179DE5EF9F1' }
)

$problems = 0
if (-not (Test-Path (Join-Path $root 'crates\nihil-core\src'))) {
    Write-Host "STOP  $root does not look like the nihil project folder." -ForegroundColor Red
    $problems++
}
foreach ($f in $files) {
    $src = Join-Path $here $f.Name
    if (-not (Test-Path $src)) {
        Write-Host "STOP  $($f.Name) is not in $here yet (Drive may still be syncing)." -ForegroundColor Red
        $problems++
        continue
    }
    if ((Get-FileHash $src -Algorithm SHA256).Hash -ne $f.Hash) {
        Write-Host "STOP  $($f.Name) is not the file I uploaded (Drive may still be syncing)." -ForegroundColor Red
        $problems++
    }
}
if (Get-Process -Name nihil -ErrorAction SilentlyContinue) {
    Write-Host "STOP  nihil is running. Close every nihil window first." -ForegroundColor Red
    $problems++
}

foreach ($f in $files) {
    Write-Host ("write  {0}  ->  {1}" -f $f.Name, (Join-Path (Join-Path $root $f.To) $f.Name))
}
if (Test-Path $installed) {
    Write-Host "write  nihil.exe  ->  $installed"
} else {
    Write-Host "skip   no installed copy at $installed"
}

$menuLine = $null
if (Test-Path $settings) {
    $text = [System.IO.File]::ReadAllText($settings)
    if ($text -match 'trash_note') {
        Write-Host "skip   $settings already mentions trash_note"
    } elseif ($text -match '(?m)^items = \[[^\r\n]*"close_tab"\]') {
        $menuLine = $Matches[0]
        Write-Host "edit   $settings : add trash_note after close_tab in the File menu"
    } else {
        Write-Host "note   no File menu line ending in close_tab in $settings; add ""trash_note"" to a menu by hand"
    }
} else {
    Write-Host "skip   no settings file at $settings (nihil writes one with trash_note on first start)"
}

if (-not $Apply) {
    Write-Host ""
    Write-Host "Check only: nothing was changed. Run again with -Apply to write." -ForegroundColor Yellow
    return
}
if ($problems -gt 0) {
    Write-Host "Nothing was written, because of the STOP lines above." -ForegroundColor Red
    return
}

foreach ($f in $files) {
    $toDir = Join-Path $root $f.To
    New-Item -ItemType Directory -Force -Path $toDir | Out-Null
    Copy-Item (Join-Path $here $f.Name) (Join-Path $toDir $f.Name) -Force
}
if (Test-Path $installed) {
    Copy-Item (Join-Path $here 'nihil.exe') $installed -Force
}
if ($menuLine) {
    Copy-Item $settings "$settings.before-trash-note" -Force
    $newLine = $menuLine -replace '"close_tab"\]$', '"close_tab", "trash_note"]'
    $text = [System.IO.File]::ReadAllText($settings).Replace($menuLine, $newLine)
    [System.IO.File]::WriteAllText($settings, $text, (New-Object System.Text.UTF8Encoding($false)))
}
Write-Host ""
Write-Host "Done. Start nihil; File now has Trash note." -ForegroundColor Green
