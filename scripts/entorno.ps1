<#
Comprueba lo que pide entorno.json (junctions, variables de usuario, ajustes de otros programas) y, con -Arreglar, rehace
lo que falte. Es lo que hará K-Lab al arrancar, mientras el programa no exista.

  powershell -ExecutionPolicy Bypass -File scripts\entorno.ps1            # solo comprobar
  powershell -ExecutionPolicy Bypass -File scripts\entorno.ps1 -Arreglar  # rehacer lo que falte

Nunca borra una carpeta de verdad: un junction solo se crea donde no hay nada o se cambia si ya era un junction.
#>
param([switch]$Arreglar)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$raiz = Split-Path $repo -Parent
$cfg = Get-Content -Raw -Encoding UTF8 (Join-Path $repo 'entorno.json') | ConvertFrom-Json
$mal = 0

function Expandir($s) { if ($null -eq $s) { return $null }; [Environment]::ExpandEnvironmentVariables($s.Replace('{raiz}', $raiz)) }
function Informe($estado, $texto) {
    $color = @{ 'OK' = 'Green'; 'ARREGLADO' = 'Yellow'; 'MAL' = 'Red'; 'AVISO' = 'Yellow' }[$estado]
    Write-Host ("{0,-10} {1}" -f $estado, $texto) -ForegroundColor $color
    if ($estado -eq 'MAL') { $script:mal++ }
}

function Revisar-Junction($j) {
    $ruta = Expandir $j.ruta; $destino = Expandir $j.destino
    $item = Get-Item -LiteralPath $ruta -Force -ErrorAction SilentlyContinue
    $actual = if ($item -and $item.LinkType -eq 'Junction') { ($item.Target | Select-Object -First 1) } else { $null }
    if ($j.solo_comprobar) {
        $base = Split-Path $destino -Parent
        if ($actual -and $actual.StartsWith($base, 'OrdinalIgnoreCase') -and (Test-Path -LiteralPath $actual)) { Informe OK "$ruta -> $actual" }
        else { Informe MAL "$ruta debería apuntar dentro de $base (ahora: $actual)" }
        return
    }
    if ($actual -and $actual.TrimEnd('\') -ieq $destino.TrimEnd('\')) { Informe OK "$ruta -> $destino"; return }
    if ($item -and -not $actual) { Informe MAL "$ruta existe y no es un junction: no se toca"; return }
    if (-not (Test-Path -LiteralPath $destino)) { Informe MAL "${ruta}: el destino $destino no existe"; return }
    if (-not $Arreglar) { Informe MAL "$ruta debería ser un junction a $destino (ahora: $actual)"; return }
    if ($item) { $item.Delete() }
    New-Item -ItemType Directory -Force -Path (Split-Path $ruta -Parent) | Out-Null
    New-Item -ItemType Junction -Path $ruta -Target $destino | Out-Null
    Informe ARREGLADO "$ruta -> $destino"
}

Write-Host "Raíz de K-Lab: $raiz`n"
foreach ($j in $cfg.junctions) { Revisar-Junction $j }
foreach ($j in $cfg.junctions_temporales.lista) { Revisar-Junction $j }

foreach ($v in $cfg.variables_usuario) {
    $quiero = Expandir $v.valor
    $hay = [Environment]::GetEnvironmentVariable($v.nombre, 'User')
    if ($hay -eq $quiero) { Informe OK "$($v.nombre) = $(if ($null -eq $quiero) { '(no existe)' } else { $quiero })"; continue }
    if (-not $Arreglar) { Informe MAL "$($v.nombre) = $hay (debería ser $(if ($null -eq $quiero) { '(no existir)' } else { $quiero }))"; continue }
    [Environment]::SetEnvironmentVariable($v.nombre, $quiero, 'User')
    Informe ARREGLADO "$($v.nombre) = $quiero"
}

foreach ($a in $cfg.ajustes_json) {
    $archivo = Expandir $a.archivo; $quiero = Expandir $a.valor
    if (-not (Test-Path -LiteralPath $archivo)) { Informe AVISO "$archivo no existe (se pondrá cuando el programa lo cree)"; continue }
    $texto = [IO.File]::ReadAllText($archivo)
    $json = $texto | ConvertFrom-Json
    if ($json.($a.clave) -eq $quiero) { Informe OK "$archivo : $($a.clave) = $quiero"; continue }
    if (-not $Arreglar) { Informe MAL "$archivo : $($a.clave) = $($json.($a.clave)) (debería ser $quiero)"; continue }
    Copy-Item -LiteralPath $archivo "$archivo.bak-entorno" -Force
    $json | Add-Member -NotePropertyName $a.clave -NotePropertyValue $quiero -Force
    [IO.File]::WriteAllText($archivo, ($json | ConvertTo-Json -Depth 20), (New-Object Text.UTF8Encoding $false))
    Informe ARREGLADO "$archivo : $($a.clave) = $quiero"
}

foreach ($c in $cfg.cortafuegos) {
    netsh advfirewall firewall show rule name="$($c.nombre)" | Out-Null
    if ($LASTEXITCODE -eq 0) { Informe OK "cortafuegos: $($c.nombre)"; continue }
    if (-not $Arreglar) { Informe MAL "cortafuegos: falta $($c.nombre) (con -Arreglar se crea, pide administrador)"; continue }
    Start-Process netsh -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList "advfirewall firewall add rule name=`"$($c.nombre)`" dir=in action=allow protocol=TCP localport=$($c.puerto) profile=$($c.perfil)"
    netsh advfirewall firewall show rule name="$($c.nombre)" | Out-Null
    if ($LASTEXITCODE -eq 0) { Informe ARREGLADO "cortafuegos: $($c.nombre)" } else { Informe MAL "cortafuegos: no se pudo crear $($c.nombre)" }
}

Write-Host ''
if ($mal) { Write-Host "$mal cosas no cuadran$(if (-not $Arreglar) { ' (con -Arreglar se rehace lo que se pueda)' })." -ForegroundColor Red; exit 1 }
Write-Host 'Todo en orden.' -ForegroundColor Green
