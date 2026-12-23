@echo off
chcp 65001 >nul
title SAVRION: make a new update key
where node >nul 2>nul
if errorlevel 1 (echo NOT MADE. This computer has no Node.js. Tell Claude.) else node "%~dp0owner.mjs" new-key
echo.
pause
