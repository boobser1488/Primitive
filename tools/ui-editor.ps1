# Opens the interface editor on assets/ui/style.toml. See
# primitive_ui_editor/README.md. Extra arguments go to the editor
# (a different style.toml, or --shot out.png).
#
# A release build because the editor paints a 1920x1080 screen on the CPU
# on every movement of a drag, and a debug build of the client's
# rasteriser does that at a few frames a second.
#
# Without the game's fat LTO: that is minutes of linking bought for a
# player's frame, and a tool gains nothing from it.
$ErrorActionPreference = 'Stop'
$env:CARGO_PROFILE_RELEASE_LTO = 'off'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
Set-Location (Join-Path $PSScriptRoot '..')
cargo run --release -p primitive_ui_editor -- @args
