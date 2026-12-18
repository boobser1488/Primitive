# Photographs the homestead worlds from a written list of shots.
#
#   pwsh tools/checks/shoot_homestead.ps1 -Build                # from a clean checkout:
#                                                        # build the game and the
#                                                        # worlds, then shoot all
#   pwsh tools/checks/shoot_homestead.ps1                       # shoot again, worlds as built
#   pwsh tools/checks/shoot_homestead.ps1 -Only 01_house,07     # names starting so
#   pwsh tools/checks/shoot_homestead.ps1 -Out D:\shots -Exe target\release\primitive_client.exe
#
# **Why a script and not a person with F2.** The pictures on the game's page
# have to be retaken every release, from the same places at the same hours,
# and a shot list a person walks by hand is re-invented every time rather than
# retaken. So every shot is a line in `tools/checks/homestead_shots.txt` -- where the
# camera stands, where it looks, what hour it is, what the sky is doing -- and
# this runs the real game once a line and keeps the frame.
#
# What it does for each line:
#
#   * copies the built world (`saves/<world>`, made by
#     `primitive_server/tests/homestead.rs`) to `saves/<world>-shot`, so every
#     shot starts from the same untouched homestead -- a fire that burned
#     through one shot's minute is alight again for the next, and a sheep
#     that wandered is back in the pen;
#   * writes the hour into the copy's `clock.txt`, keeping its day: the day is
#     the season the world was built in, and only the hour belongs to a shot;
#   * opens it with `PRIMITIVE_AUTOSTART`, stands the camera with
#     `PRIMITIVE_EYE` and `PRIMITIVE_LOOK`, hides the interface with
#     `PRIMITIVE_NO_HUD`, sets the weather with `PRIMITIVE_CHAT_SEND`, keeps
#     one frame with `PRIMITIVE_SHOT` and lets the game close itself with
#     `PRIMITIVE_BENCH`. The game is never killed from outside.
#
# **The settings are the Ultra step, at the screen's own size, and they are
# put back.** Every run of the game writes `client_settings.toml` on the way
# out, so the player's own file is copied aside first and restored at the end
# -- even when a shot fails. Sound is off for the length of it: a dozen games
# opening and closing in a row is not something to hear.

param(
    [string]$Shots = "",
    [string]$Out = "",
    [string]$Exe = "",
    [string]$Game = "",
    [string]$Only = "",
    # Build the release game and both worlds (`saves/homestead` and
    # `saves/homestead-winter`) first. The worlds are rebuilt from nothing
    # every time, so a change to the builder or to the generator is in the
    # next set of pictures.
    [switch]$Build
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $Game) { $Game = $repo }
if (-not $Shots) { $Shots = Join-Path $repo "tools\homestead_shots.txt" }
if (-not $Out) { $Out = Join-Path $env:USERPROFILE "Downloads\primitive-shots\homestead" }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo "target" }
if (-not [IO.Path]::IsPathRooted($target)) { $target = Join-Path $repo $target }
if (-not $Exe) { $Exe = Join-Path $target "release\primitive_client.exe" }
if ($Build) {
    Push-Location $repo
    try {
        cargo build --release -p primitive_client
        if ($LASTEXITCODE -ne 0) { throw "the game did not build" }
        # The builder is a test marked #[ignore]: it starts a real server on
        # the world directory, builds through it, refuses to save a world
        # with anything hanging in the air, and saves.
        $env:PRIMITIVE_WORLD_DIR = Join-Path $Game "saves\homestead"
        cargo test -p primitive_server --test homestead -- --ignored --nocapture
        if ($LASTEXITCODE -ne 0) { throw "the homestead did not build -- see the [floating] lines above" }
    }
    finally {
        Remove-Item Env:PRIMITIVE_WORLD_DIR -ErrorAction SilentlyContinue
        Pop-Location
    }
}
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null

$settings = Join-Path $Game "client_settings.toml"
$backup = Join-Path $Game "client_settings.toml.before-shots"
if (Test-Path $settings) { Copy-Item $settings $backup -Force }

# The Ultra step of the graphics screen, row for row (`settings::Preset::Ultra`),
# and the rest of what a photograph wants: borderless at the screen's size, no
# debug panel, no sound.
$photo = [ordered]@{
    "fullscreen" = "true"
    # A photograph's lens, not a player's: the game's default is a wide 100
    # degrees for seeing what is beside you, and at that width a house in
    # the middle of a picture is small and the edges bend.
    "fov_degrees" = "70.0"
    "vsync" = "true"
    "render_distance_chunks" = "24"
    "resolution_scale" = "1.0"
    "msaa" = "8"
    "anisotropy" = "16"
    "shadows" = '"soft"'
    "shadow_distance" = "192.0"
    "plant_shadows" = '"all"'
    "fire_shadows" = '"all"'
    "lighting" = '"high"'
    "block_shade" = "true"
    "sky_scale" = "1"
    "fog_enabled" = "true"
    "ambient_occlusion" = "0.6"
    "detail_distance" = "1.0"
    "lod_distance_chunks" = "0"
    "lod_quality" = '"fine"'
    "cloudiness" = "0.45"
    "transparent_leaves_chunks" = "1000"
    "relief_chunks" = "8"
    "grass_density" = '"lush"'
    "wind_sway" = '"full"'
    "debug_overlay_on_start" = "false"
    "master_volume" = "0.0"
    "music_volume" = "0.0"
}

function Write-PhotoSettings {
    $lines = @()
    if (Test-Path $backup) { $lines = Get-Content $backup }
    $seen = @{}
    $out = New-Object System.Collections.Generic.List[string]
    $inTable = $false
    foreach ($line in $lines) {
        if ($line -match '^\s*\[') {
            if (-not $inTable) {
                # The top-level keys end at the first table: anything the
                # player's file did not have goes in before it.
                foreach ($key in $photo.Keys) {
                    if (-not $seen.ContainsKey($key)) { $out.Add("$key = $($photo[$key])") }
                }
                $inTable = $true
            }
            $out.Add($line)
            continue
        }
        if (-not $inTable -and $line -match '^\s*([a-z_]+)\s*=') {
            $key = $Matches[1]
            if ($photo.Contains($key)) {
                $out.Add("$key = $($photo[$key])")
                $seen[$key] = $true
                continue
            }
        }
        $out.Add($line)
    }
    if (-not $inTable) {
        foreach ($key in $photo.Keys) {
            if (-not $seen.ContainsKey($key)) { $out.Add("$key = $($photo[$key])") }
        }
    }
    Set-Content -Path $settings -Value $out -Encoding UTF8
}

$saves = Join-Path $Game "saves"
$taken = @()
try {
    foreach ($raw in Get-Content $Shots) {
        $line = $raw.Trim()
        if (-not $line -or $line.StartsWith("#")) { continue }
        $f = $line -split '\s+'
        if ($f.Count -lt 8) { Write-Warning "skipped (needs 8 fields): $line"; continue }
        $name, $world, $eye, $yaw, $pitch, $hour, $weather, $wait = $f[0..7]
        if ($Only) {
            $wanted = $Only -split ','
            if (-not ($wanted | Where-Object { $name.StartsWith($_) })) { continue }
        }
        $source = Join-Path $saves $world
        if (-not (Test-Path $source)) { throw "no world $source -- build it first (primitive_server/tests/homestead.rs)" }
        $copyName = "$world-shot"
        $copy = Join-Path $saves $copyName
        if (Test-Path $copy) { Remove-Item -Recurse -Force $copy }
        Copy-Item -Recurse $source $copy
        # The name the world list knows it by is the one in world.toml.
        (Get-Content (Join-Path $copy "world.toml")) -replace '^name = .*', "name = `"$copyName`"" |
            Set-Content (Join-Path $copy "world.toml") -Encoding UTF8
        $clock = Join-Path $copy "clock.txt"
        $day = 0.0
        if (Test-Path $clock) { $day = [math]::Floor([double]::Parse((Get-Content $clock -Raw).Trim(), [Globalization.CultureInfo]::InvariantCulture)) }
        $when = $day + [double]::Parse($hour, [Globalization.CultureInfo]::InvariantCulture)
        Set-Content -Path $clock -Value $when.ToString([Globalization.CultureInfo]::InvariantCulture) -NoNewline

        Write-PhotoSettings
        $png = Join-Path $Out "$name.png"
        if (Test-Path $png) { Remove-Item $png }
        $env:PRIMITIVE_AUTOSTART = $copyName
        $env:PRIMITIVE_EYE = $eye
        $env:PRIMITIVE_LOOK = "$yaw $pitch"
        $env:PRIMITIVE_NO_HUD = "1"
        $env:PRIMITIVE_DEBUG_PANEL = "0"
        $env:PRIMITIVE_SHOT = $png
        $env:PRIMITIVE_SHOT_AFTER = $wait
        $env:PRIMITIVE_BENCH = ([double]$wait + 12).ToString([Globalization.CultureInfo]::InvariantCulture)
        $env:PRIMITIVE_CHAT_SEND = "/weather $weather"
        Write-Host "[$name] $world, eye $eye, look $yaw $pitch, hour $hour, $weather"
        $logs = Join-Path $Out "logs"
        New-Item -ItemType Directory -Force $logs | Out-Null
        $log = Join-Path $logs "$name.log"
        $proc = Start-Process -FilePath $Exe -WorkingDirectory $Game -PassThru -NoNewWindow `
            -RedirectStandardOutput $log -RedirectStandardError "$log.err"
        $proc.WaitForExit()
        if (Test-Path $png) { $taken += $png } else { Write-Warning "[$name] no picture; see $log" }
        Remove-Item -Recurse -Force $copy -ErrorAction SilentlyContinue
    }
}
finally {
    foreach ($v in "PRIMITIVE_AUTOSTART", "PRIMITIVE_EYE", "PRIMITIVE_LOOK", "PRIMITIVE_NO_HUD", "PRIMITIVE_DEBUG_PANEL",
        "PRIMITIVE_SHOT", "PRIMITIVE_SHOT_AFTER", "PRIMITIVE_BENCH", "PRIMITIVE_CHAT_SEND") {
        Remove-Item "Env:$v" -ErrorAction SilentlyContinue
    }
    if (Test-Path $backup) { Move-Item $backup $settings -Force }
}
Write-Host "$($taken.Count) picture(s) in $Out"
