@echo off
rem inkling's command for the terminal: `inkling triage`. It runs on the app's own runtime.
setlocal EnableExtensions DisableDelayedExpansion
set "ELECTRON_RUN_AS_NODE=1"
set "INKLING_LAUNCHED_AS=inkling"
if exist "%~dp0..\..\inkling.exe" goto run
echo inkling is no longer installed beside this command. 1>&2
exit /b 127
:run
"%~dp0..\..\inkling.exe" "%~dp0..\app.asar\dist\desktop\cli.mjs" %*
exit /b %ERRORLEVEL%
