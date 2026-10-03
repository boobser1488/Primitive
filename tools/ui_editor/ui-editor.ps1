# Opens the Python interface editor on assets/ui/style.toml.
# See README_RU.md. Arguments go to ui_editor.py (--sheet, --screen, ...).
#
# What it does, every time, and only what is missing:
#   1. tools/ui_editor/.venv -- the editor's own Python, with PySide6 from
#      requirements.txt. Nothing is installed globally.
#   2. primitive_ui_editor.exe -- the Rust program that draws the game's
#      screens for the editor (--dump). Built once, release without the
#      game's fat LTO (minutes of linking that a tool gains nothing from).
#      After that, changing the editor never needs Rust again.
#   3. Runs the editor with pythonw (no console window behind it).
#
# Messages are in English: Windows PowerShell 5 reads a script without a
# byte-order mark in the ANSI code page, and Russian here came out garbled.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = (Resolve-Path (Join-Path $here '..\..')).Path
$venv = Join-Path $here '.venv'
$py = Join-Path $venv 'Scripts\python.exe'
$pyw = Join-Path $venv 'Scripts\pythonw.exe'

function Find-Python {
    foreach ($candidate in @(@('py', '-3'), @('python'), @('python3'))) {
        $exe = $candidate[0]
        $rest = @($candidate | Select-Object -Skip 1)
        try {
            $version = & $exe @rest -c 'import sys; print(sys.version_info >= (3, 11))' 2>$null
            if ($LASTEXITCODE -eq 0 -and $version -eq 'True') { return , $candidate }
        } catch { }
    }
    return $null
}

if (-not (Test-Path $py)) {
    $base = Find-Python
    if (-not $base) {
        Write-Host 'Python 3.11 or newer was not found. Install it from https://www.python.org/downloads/ and run this again.'
        exit 1
    }
    Write-Host "Creating the editor's Python in $venv ..."
    $exe = $base[0]
    $rest = @($base | Select-Object -Skip 1)
    & $exe @rest -m venv $venv
    if ($LASTEXITCODE -ne 0) { exit 1 }
}

# Requirements, installed again only when requirements.txt changed.
$requirements = Join-Path $here 'requirements.txt'
$marker = Join-Path $venv 'requirements.installed'
$want = Get-Content -Raw $requirements
$have = if (Test-Path $marker) { Get-Content -Raw $marker } else { '' }
if ($want -ne $have) {
    Write-Host 'Installing PySide6 into the editor''s Python (once) ...'
    & $py -m pip install --disable-pip-version-check -r $requirements
    if ($LASTEXITCODE -ne 0) { exit 1 }
    Set-Content -NoNewline -Path $marker -Value $want
}

# The program that draws the screens.
$exe = & $py -c "import sys; sys.path.insert(0, r'$here'); import model; print(model.find_renderer() or '')"
if (-not $exe) {
    Write-Host 'Building primitive_ui_editor, which draws the screens for the editor (once) ...'
    $env:CARGO_PROFILE_RELEASE_LTO = 'off'
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
    Push-Location $repo
    try { cargo build --release -p primitive_ui_editor } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { exit 1 }
}

& $pyw (Join-Path $here 'ui_editor.py') @args
