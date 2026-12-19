@echo off
rem Compila zonos3.cpp con CUDA. Uso: compilar.bat <carpeta del codigo> <carpeta de salida, dentro de servers\ggml>
rem Sin bloques if ( ... ): el "(x86)" de PATH los cierra antes de tiempo.
set "VS=C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools"
call "%VS%\VC\Auxiliary\Build\vcvars64.bat" >nul
if not defined CUDA_PATH set "CUDA_PATH=C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v13.5"
set "PATH=%CUDA_PATH%\bin;%VS%\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin;%VS%\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja;%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~1\servers\ggml" || exit /b 1
set "NVCC=%CUDA_PATH:\=/%/bin/nvcc.exe"
cmake --fresh -G Ninja -B "%~2" -DCMAKE_BUILD_TYPE=Release -DGGML_CUDA=ON -DCMAKE_CUDA_ARCHITECTURES=89 "-DCMAKE_CUDA_COMPILER=%NVCC%" || exit /b 1
cmake --build "%~2" --parallel 14 || exit /b 1
echo COMPILADO
