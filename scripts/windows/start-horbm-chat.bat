@echo off
rem SPDX-License-Identifier: MIT
rem Copyright (c) 2026 Galion Labs
rem One-click Windows launcher for the HORBM text-only chat on 127.0.0.1:7884.
rem Starts the server inside WSL Galion-Ubuntu, waits for /chat, opens the
rem default browser, and stops when this window gets Ctrl+C.
rem Never binds or probes 7881. Galion on this laptop lives on G:\galion only.

setlocal EnableExtensions EnableDelayedExpansion
if /I "%~1"=="--wait-open" goto :wait_open

if not exist G:\ (
  echo G: is not available. On this laptop Galion lives only under G:\galion. Refusing to continue.
  exit /b 1
)

if not exist "G:\galion\tmp\win" mkdir "G:\galion\tmp\win"
set "TEMP=G:\galion\tmp\win"
set "TMP=G:\galion\tmp\win"

set "DISTRO=%GALION_WSL_DISTRO%"
if "%DISTRO%"=="" set "DISTRO=Galion-Ubuntu"

set "PORT=7884"
if not "%GALION_HORBM_CHAT_PORT%"=="" set "PORT=%GALION_HORBM_CHAT_PORT%"
if "%PORT%"=="7881" (
  echo Refusing port 7881. Live Galion One stays on 127.0.0.1:7881. This launcher uses 7884.
  exit /b 1
)
if not "%PORT%"=="7884" (
  echo This launcher is pinned to 127.0.0.1:7884. Unset GALION_HORBM_CHAT_PORT or set it to 7884.
  exit /b 1
)

set "CHAT_URL=http://127.0.0.1:7884/chat"
set "REPO_WIN="
if exist "G:\galion\work\galion-one-voice\LOCKS.toml" set "REPO_WIN=G:\galion\work\galion-one-voice"
if "%REPO_WIN%"=="" if exist "G:\galion\src\galion-one-voice\LOCKS.toml" set "REPO_WIN=G:\galion\src\galion-one-voice"
if "%REPO_WIN%"=="" (
  echo Repo is not at G:\galion\work\galion-one-voice or G:\galion\src\galion-one-voice.
  exit /b 1
)

set "WSL_CHECKOUT=%GALION_WSL_CHECKOUT%"
if "%WSL_CHECKOUT%"=="" (
  if /I "%REPO_WIN%"=="G:\galion\work\galion-one-voice" set "WSL_CHECKOUT=/mnt/g/galion/work/galion-one-voice"
  if /I "%REPO_WIN%"=="G:\galion\src\galion-one-voice" set "WSL_CHECKOUT=/mnt/g/galion/src/galion-one-voice"
)

where wsl >nul 2>&1
if errorlevel 1 (
  echo wsl.exe is not on PATH. Install WSL and the Galion-Ubuntu distro first.
  exit /b 1
)

if not exist "%REPO_WIN%\scripts\windows\start-horbm-chat.wsl.sh" (
  echo Missing %REPO_WIN%\scripts\windows\start-horbm-chat.wsl.sh
  exit /b 1
)

echo distro=%DISTRO%
echo checkout_win=%REPO_WIN%
echo checkout_wsl=%WSL_CHECKOUT%
echo chat=%CHAT_URL%
echo live_voice=127.0.0.1:7881 untouched

call :chat_up
if "%CHAT_READY%"=="1" (
  echo already_listening=%CHAT_URL%
  start "" "%CHAT_URL%"
  echo Opened the default browser. This window did not start a new server.
  exit /b 0
)

echo starting WSL text-chat server on 127.0.0.1:7884
start "horbm-chat-open" /MIN cmd /c ""%~f0" --wait-open"

wsl -d %DISTRO% -- bash -lc "export GALION_WSL_CHECKOUT='%WSL_CHECKOUT%'; export GALION_HORBM_CHAT_PORT=7884; bash '%WSL_CHECKOUT%/scripts/windows/start-horbm-chat.wsl.sh'"
set "WSL_EXIT=%ERRORLEVEL%"
echo stopped=127.0.0.1:7884 exit=%WSL_EXIT%
exit /b %WSL_EXIT%

:wait_open
if exist "G:\galion\tmp\win" set "TEMP=G:\galion\tmp\win"
set "CHAT_URL=http://127.0.0.1:7884/chat"
set /a TRIES=0
:wait_loop
curl.exe -s -o NUL -m 2 -w "%%{http_code}" "%CHAT_URL%" > "%TEMP%\horbm-chat-code.txt" 2>nul
set "CODE="
if exist "%TEMP%\horbm-chat-code.txt" set /p CODE=<"%TEMP%\horbm-chat-code.txt"
if "%CODE%"=="200" (
  echo listen=%CHAT_URL%
  start "" "%CHAT_URL%"
  exit /b 0
)
set /a TRIES+=1
if %TRIES% GEQ 600 exit /b 1
timeout /t 1 /nobreak >nul
goto :wait_loop

:chat_up
set "CHAT_READY=0"
curl.exe -s -o NUL -m 2 -w "%%{http_code}" "%CHAT_URL%" > "%TEMP%\horbm-chat-code.txt" 2>nul
if exist "%TEMP%\horbm-chat-code.txt" (
  set /p CODE=<"%TEMP%\horbm-chat-code.txt"
  if "!CODE!"=="200" set "CHAT_READY=1"
)
goto :eof
