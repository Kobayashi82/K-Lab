# Actualiza un motor de voz (lo llama K-Lab). Sube solo su libreria: torch y lo demas se quedan como estan en uv.lock.
# Si la nueva no funciona con el servicio, lo deja todo como estaba.
param([Parameter(Mandatory)][ValidateSet('libra', 'parakeet')][string]$Motor)

$dir = Join-Path $PSScriptRoot $Motor
Set-Location $dir
$env:HF_HUB_OFFLINE = '1'
$utf8 = New-Object Text.UTF8Encoding $false
$antes = @{}
foreach ($f in 'pyproject.toml', 'uv.lock') { $antes[$f] = [IO.File]::ReadAllBytes("$dir\$f") }

function Stop-Update([string]$motivo) {
    Write-Host 'Se deja como estaba.'
    foreach ($f in $antes.Keys) { [IO.File]::WriteAllBytes("$dir\$f", $antes[$f]) }
    uv sync --frozen --color never
    Write-Host "ERROR: $motivo"
    exit 1
}

if ($Motor -eq 'libra') {
    # No publica versiones: se fija el ultimo commit, para poder volver exactamente al de antes.
    $paquete = 'libra-tts'
    $modelo = '..\..\..\Modelos\Voz\Libra'
    $repo = 'https://github.com/ekambrar100/Libra-TTS'
    $sha = ("$(git -c credential.helper= ls-remote $repo refs/heads/main)" -split '\s')[0]
    if ($sha -notmatch '^[0-9a-f]{40}$') { Stop-Update "no se ha podido preguntar a $repo" }
    $t = [IO.File]::ReadAllText("$dir\pyproject.toml")
    $nuevo = [regex]::Replace($t, 'Libra-TTS/archive/[^"]+\.zip', "Libra-TTS/archive/$sha.zip")
    [IO.File]::WriteAllText("$dir\pyproject.toml", $nuevo, $utf8)
} else {
    $paquete = 'onnx-asr'
    $modelo = '..\..\..\Modelos\Voz\Parakeet v3'
}

uv lock --upgrade-package $paquete --color never
if ($LASTEXITCODE) { Stop-Update 'uv no ha podido elegir las versiones' }
uv sync --frozen --color never
if ($LASTEXITCODE) { Stop-Update 'uv no ha podido instalar la version nueva' }

Write-Host 'Probando que funciona con el servicio...'
& .\.venv\Scripts\python.exe "servicio_$Motor.py" --modelo $modelo --comprobar
if ($LASTEXITCODE) { Stop-Update 'la version nueva no funciona con el servicio de K-Lab' }
exit 0
