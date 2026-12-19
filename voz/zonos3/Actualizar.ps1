# Actualiza ZONOS3 (lo llama K-Lab): baja su codigo, lo compila aparte y lo prueba. Si algo falla, se queda como estaba.
$ErrorActionPreference = 'Continue'
$raiz = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$codigo = Join-Path $raiz 'Voz\ZONOS3'
$modelo = Join-Path $raiz 'Modelos\Voz\ZONOS3 Mini'
$ggml = Join-Path $codigo 'servers\ggml'
$antes = "$(git -C $codigo rev-parse HEAD)".Trim()

function Stop-Update([string]$motivo) {
    Write-Host 'Se deja como estaba.'
    if (Test-Path "$ggml\build-anterior") {
        Remove-Item "$ggml\build-cuda" -Recurse -Force -ErrorAction SilentlyContinue
        Rename-Item "$ggml\build-anterior" 'build-cuda'
    }
    Remove-Item "$ggml\build-nueva" -Recurse -Force -ErrorAction SilentlyContinue
    git -C $codigo checkout -q $antes
    git -C $codigo submodule update --init --recursive -q
    Write-Host "ERROR: $motivo"
    exit 1
}

if ($antes -notmatch '^[0-9a-f]{40}$') { Write-Host "ERROR: $codigo no es un repo de git"; exit 1 }
git -C $codigo fetch -q origin
if ($LASTEXITCODE) { Stop-Update 'no se ha podido bajar el codigo nuevo' }
git -C $codigo checkout -q origin/HEAD
if ($LASTEXITCODE) { Stop-Update 'no se ha podido poner el codigo nuevo' }
git -C $codigo submodule update --init --recursive
if ($LASTEXITCODE) { Stop-Update 'no se han podido bajar sus submodulos' }

Write-Host 'Compilando (unos minutos)...'
Remove-Item "$ggml\build-nueva" -Recurse -Force -ErrorAction SilentlyContinue
& "$PSScriptRoot\compilar.bat" $codigo 'build-nueva'
if ($LASTEXITCODE) { Stop-Update 'no compila' }

Rename-Item "$ggml\build-cuda" 'build-anterior'
if (-not $?) { Stop-Update 'no se ha podido apartar la version de antes' }
Rename-Item "$ggml\build-nueva" 'build-cuda'
Write-Host 'Probando que funciona con el servicio...'
& "$PSScriptRoot\.venv\Scripts\python.exe" "$PSScriptRoot\servicio_zonos3.py" --modelo $modelo --comprobar
if ($LASTEXITCODE) { Stop-Update 'la version nueva no funciona con el servicio de K-Lab' }
Remove-Item "$ggml\build-anterior" -Recurse -Force
exit 0
