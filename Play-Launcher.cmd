@echo off
rem Opens the Americas Recomp desktop launcher (game library, settings, mods, Play).
rem Play-Americas.cmd launches the game directly; this opens the launcher UI instead.
setlocal
set "EXE=%~dp0americas-launcher.exe"
if not exist "%EXE%" set "EXE=%~dp0target\release\americas-launcher.exe"
if not exist "%EXE%" set "EXE=%~dp0target\debug\americas-launcher.exe"
if exist "%EXE%" (
  start "" "%EXE%"
  exit /b 0
)
echo Building the launcher (first run only)...
pushd "%~dp0"
cargo run --release -p launcher
popd
