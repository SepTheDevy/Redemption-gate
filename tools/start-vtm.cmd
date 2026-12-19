@echo off
setlocal
cd /d "%~dp0"
set "VTM_JRE21=%~dp0jre"
set "VTM_JRE21_PATCH=%~dp0jvm-patch\java.base"
set "VTM_MEDIA_LIBS=%~dp0lib"
"%~dp0vtm.exe" %*
