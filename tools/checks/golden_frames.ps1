# The golden frames: what the game draws, hashed, before the engine moves.
#
#   pwsh tools/checks/golden_frames.ps1            # draw everything, write engine_gates/golden.txt
#   pwsh tools/checks/golden_frames.ps1 --check    # draw everything again, compare, exit 1 on a difference
#   pwsh tools/checks/golden_frames.ps1 --check -Keep D:\frames   # ...and keep the pictures to look at
#
# **Why.** Every step of `docs/engine/bad_engine_plan.md` is a move: code changes
# crate and nothing else. A move that changed a picture -- a shader specialised
# in a different order, an atlas laid out one layer off, a widget whose
# quad came out of a re-export a pixel wider -- builds, passes every test
# that asserts a property, and is found by a player. A hash of the picture
# is the one check that cannot be satisfied by anything but the same picture.
#
# **What is drawn**, all of it offscreen, none of it a window (no
# `PRIMITIVE_SHOT`, which opens the game):
#
#   * ui/   the interface through `ui/snapshot.rs` -- a rasteriser on the CPU,
#           so these hashes are the same on any machine;
#   * gpu/  the offscreen repros through `engine::test_gpu` -- the real
#           pipelines on the real card, so these hashes are only comparable
#           on the same machine with the same driver. A `--check` on another
#           card says so and compares the interface alone.
#
# **The same binary every time**: `--profile quick` (CLAUDE.md: the same
# floating point as `release`, half the build). The terrain and water repros
# read `client_settings.toml` beside the repository when there is one, so its
# hash is written into the header and a `--check` against a different file is
# refused rather than reported as forty changed pictures.
#
# Every `PRIMITIVE_*`, `BAD_*` (the engine reads its own spelling of each
# switch after the game's, `bad_engine_render::switch`), `UI_*` and repro
# switch in the environment is cleared for the run and put back after: a
# stray `PRIMITIVE_OPT_LOD` (or `BAD_OPT_LOD`) in the shell would otherwise
# be a golden frame of a build nobody ships.

param(
    [switch]$Check,
    [string]$Keep = "",
    [string]$CargoProfile = "quick",
    [Parameter(ValueFromRemainingArguments = $true)] $Rest
)

$ErrorActionPreference = "Stop"
if ($Rest -contains "--check") { $Check = $true }

$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$golden = Join-Path $root "engine_gates/golden.txt"
$out = if ($Keep) { $Keep } else { Join-Path ([System.IO.Path]::GetTempPath()) ("primitive-golden-" + [guid]::NewGuid().ToString("N").Substring(0, 8)) }
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force (Join-Path $out "ui") | Out-Null
New-Item -ItemType Directory -Force (Join-Path $out "gpu") | Out-Null

# The interface. Every `ui::snapshot` tool whose output depends on nothing
# but the code -- the ones that read a world off disk (`UI_SNAPSHOT_WORLD`),
# compare against a folder of "before" pictures (`layout_sheet_snapshot`) or
# draw a block model through the hand pose's own directory are left out.
$uiTests = @(
    "ui::snapshot::ui_snapshot",
    "ui::snapshot::nav_snapshot",
    "ui::snapshot::journal_snapshot",
    "ui::snapshot::thumb_controls_snapshot",
    "ui::snapshot::touch_zones_snapshot",
    "ui::snapshot::ui_audit_snapshot",
    "ui::snapshot::touch_inventory_snapshot",
    "ui::snapshot::thermometer_snapshot",
    "ui::snapshot::style_audit_snapshot",
    "ui::snapshot::inventory_menu_snapshot",
    "ui::snapshot::menu_pass_snapshot",
    "ui::snapshot::chat_and_body_snapshot",
    "ui::snapshot::every_language_snapshot",
    "ui::snapshot::small_window_text_snapshot",
    "ui::snapshot::glass_after_the_menu_snapshot"
)

# The GPU repros the plan names (section 4, "golden frames byte-identical"):
# the atlas split against the atlas whole, the shadows' edges, the slopes,
# the water. `lod_bands_repro` is a triangle count and draws no picture, so it
# is in `baseline.md` instead.
#
# The atlas is held by the prints test, which draws one floor through the
# atlas whole and split at 256 and asserts they match. The tool beside it,
# `what_a_split_atlas_draws`, is left out: on 2026-10-25 it panicked on its
# own "the floor did not fill the picture" (497362 lit pixels of the 518400
# it wants, with the atlas at 1233 layers) before it had saved the cut-out
# pass, so it could not be a gate until that floor is looked at again.
$gpuTests = @(
    "engine::renderer::atlas_split_repro::prints_drawn_through_an_atlas_split_at_256_are_the_pictures_drawn_through_it_whole",
    "engine::renderer::model_light_repro::shadow_edges::what_shadow_edges_look_like",
    "engine::renderer::terrain_repro::what_the_slopes_look_like",
    "engine::renderer::water_repro::what_water_looks_like_in_a_generated_world",
    "engine::renderer::water_repro::what_ice_on_water_looks_like",
    "engine::renderer::water_repro::what_water_looks_like_beside_partial_blocks"
)

$cleared = @{}
foreach ($item in Get-ChildItem Env:) {
    if ($item.Name -match '^(PRIMITIVE_|BAD_|UI_|GPU_REPRO|BLOCK_MODEL|HAND_POSE|TERRAIN_|WATER_|EDGE_|SHADOW_|LEAFICE_|JUNCTION_|ATLAS_SPLIT|BAR_TAG|ORBIT_|TARN_)') {
        $cleared[$item.Name] = $item.Value
        Remove-Item "Env:$($item.Name)"
    }
}

function Invoke-Tests([string[]]$Tests, [hashtable]$Vars) {
    foreach ($name in $Vars.Keys) { Set-Item "Env:$name" $Vars[$name] }
    try {
        # One thread: the snapshot tools share the skin and the layout as
        # globals, and the GPU tests share one device (`test_gpu`), so the
        # order is the file's and nothing races.
        & cargo test -p primitive_client --lib --profile $CargoProfile -- --include-ignored --exact --test-threads=1 @Tests
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed ($LASTEXITCODE)" }
    } finally {
        foreach ($name in $Vars.Keys) { Remove-Item "Env:$name" -ErrorAction SilentlyContinue }
    }
}

function Get-Hashes {
    $lines = @()
    foreach ($file in Get-ChildItem -Recurse -File -Path $out -Filter *.png | Sort-Object FullName) {
        $relative = $file.FullName.Substring($out.Length).TrimStart('\', '/').Replace('\', '/')
        $hash = (Get-FileHash -Algorithm SHA256 -Path $file.FullName).Hash.ToLowerInvariant()
        $lines += "$hash  $relative"
    }
    return ,$lines
}

# Every graphics card on the PCI bus, with its driver. All of them, not the
# one `test_gpu` picks: wgpu asks for high performance and gets the discrete
# card, but which one that is belongs to wgpu, and a driver update on either
# card is a different machine as far as a hash is concerned. Not the virtual
# adapters (a remote-desktop display sits first in the list on this machine
# and draws nothing).
$cards = Get-CimInstance Win32_VideoController | Where-Object { $_.PNPDeviceID -like 'PCI\*' } | Sort-Object Name
$device = if ($cards) { ($cards | ForEach-Object { "$($_.Name) / driver $($_.DriverVersion)" }) -join "; " } else { "unknown" }
$settingsFile = Join-Path $root "client_settings.toml"
$settings = if (Test-Path $settingsFile) { (Get-FileHash -Algorithm SHA256 $settingsFile).Hash.ToLowerInvariant() } else { "absent" }

try {
    Invoke-Tests $uiTests @{
        UI_SNAPSHOT_DIR = (Join-Path $out "ui")
    }
    Invoke-Tests $gpuTests @{
        GPU_REPRO_DIR = (Join-Path $out "gpu")
    }
} finally {
    foreach ($name in $cleared.Keys) { Set-Item "Env:$name" $cleared[$name] }
}

$now = Get-Hashes
if ($now.Count -eq 0) { throw "no pictures were written to $out" }

if (-not $Check) {
    $header = @(
        "# Golden frames: SHA-256 of every picture tools/checks/golden_frames.ps1 draws.",
        "# Written $(Get-Date -Format 'yyyy-MM-dd') from $(git -C $root rev-parse --short HEAD), --profile $CargoProfile.",
        "#",
        "# ui/  is drawn on the CPU (ui/snapshot.rs): comparable on any machine.",
        "# gpu/ is drawn by the card through the real pipelines: comparable ONLY",
        "#      on the same machine with the same driver. On another, take a new",
        "#      golden there from the commit before the change, then check.",
        "#",
        "# device: $device",
        "# client_settings.toml: $settings",
        "#"
    )
    ($header + $now) -join "`n" | Set-Content -NoNewline -Encoding utf8 $golden
    Add-Content -Encoding utf8 $golden ""
    Write-Host "wrote $($now.Count) hashes to $golden"
} else {
    $text = Get-Content $golden
    $pinnedDevice = ($text | Where-Object { $_ -like "# device: *" }) -replace '^# device: ', ''
    $pinnedSettings = ($text | Where-Object { $_ -like "# client_settings.toml: *" }) -replace '^# client_settings.toml: ', ''
    if ($pinnedSettings -ne $settings) {
        throw "client_settings.toml is not the one the golden frames were taken with ($pinnedSettings, now $settings): move it aside or take a new golden"
    }
    $sameCard = $pinnedDevice -eq $device
    if (-not $sameCard) {
        Write-Host "golden.txt was taken on '$pinnedDevice', this is '$device': comparing the interface only"
    }
    $pinned = @{}
    foreach ($line in $text | Where-Object { $_ -and -not $_.StartsWith("#") }) {
        $hash, $path = $line -split '  ', 2
        $pinned[$path] = $hash
    }
    $seen = @{}
    $faults = @()
    foreach ($line in $now) {
        $hash, $path = $line -split '  ', 2
        $seen[$path] = $true
        if (-not $sameCard -and $path.StartsWith("gpu/")) { continue }
        if (-not $pinned.ContainsKey($path)) { $faults += "new:     $path" }
        elseif ($pinned[$path] -ne $hash) { $faults += "changed: $path" }
    }
    foreach ($path in $pinned.Keys) {
        if (-not $sameCard -and $path.StartsWith("gpu/")) { continue }
        if (-not $seen.ContainsKey($path)) { $faults += "gone:    $path" }
    }
    if ($faults.Count -gt 0) {
        $faults | Sort-Object | ForEach-Object { Write-Host $_ }
        Write-Host "$($faults.Count) of $($now.Count) frames differ from engine_gates/golden.txt; pictures in $out"
        exit 1
    }
    Write-Host "all $($now.Count) frames match engine_gates/golden.txt"
}

if (-not $Keep) { Remove-Item -Recurse -Force $out }
