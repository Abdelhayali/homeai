@echo off
rem Fork build helper: MSVC + Rust + Bun + JDK + Android SDK/NDK on PATH, then run the given command.
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
set "PATH=%USERPROFILE%\.cargo\bin;D:\tools\bun-windows-x64;D:\tools\jdk-17.0.21.1+2\bin;%PATH%"
set "JAVA_HOME=D:\tools\jdk-17.0.21.1+2"
set "ANDROID_HOME=%LOCALAPPDATA%\Android\Sdk"
for /d %%n in ("%LOCALAPPDATA%\Android\Sdk\ndk\*") do set "NDK_HOME=%%n"
%*
