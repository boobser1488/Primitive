@echo off
rem Opens the interface editor on assets/ui/style.toml. See primitive_ui_editor/README.md.
cd /d "%~dp0.."
rem Without the game's fat LTO: a tool gains nothing from minutes of linking.
set CARGO_PROFILE_RELEASE_LTO=off
set CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo run --release -p primitive_ui_editor -- %*
if errorlevel 1 pause
