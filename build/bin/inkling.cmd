@echo off
rem inkling's commands for the terminal. `inkling triage` runs on the app's own runtime. The rest
rem ask the library, and are a program of their own; `src/agent/commands.ts` lists the same words.
setlocal EnableExtensions DisableDelayedExpansion
for %%c in (search list get file spaces add mcp) do if "%~1"=="%%c" goto library
set "ELECTRON_RUN_AS_NODE=1"
set "INKLING_LAUNCHED_AS=inkling"
if exist "%~dp0..\..\inkling.exe" goto run
echo inkling is no longer installed beside this command. 1>&2
exit /b 127
:run
"%~dp0..\..\inkling.exe" "%~dp0..\app.asar\dist\desktop\cli.mjs" %*
exit /b %ERRORLEVEL%
:library
"%~dp0..\library-service\inkling-command.exe" %*
exit /b %ERRORLEVEL%
