@echo off
rem Starts project-americas-recomp with hardware ray tracing (scripts\play-americas.ps1; options pass through).
rem   Play-Americas.cmd                 play
rem   Play-Americas.cmd -Preload        make every shader and the loading pipelines first
rem   Play-Americas.cmd -WaterLightOff  leave the water's tiled light out
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-americas.ps1" %*
pause
