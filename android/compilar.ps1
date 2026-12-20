<#
  K-Lab para Android: compila el APK firmado en android\dist\K-Lab-<versión>.apk, sin Gradle: aapt2 → javac → d8 →
  zipalign → apksigner. Detalles en android\README.md
    powershell -ExecutionPolicy Bypass -File android\compilar.ps1             compila
    powershell -ExecutionPolicy Bypass -File android\compilar.ps1 -Publicar   y la deja en K-Lab para descargarla (Ajustes)
  Hace falta el JDK (17 o 21: JAVA_HOME) y el SDK de Android (ANDROID_HOME) con platforms\android-34 y build-tools\36.0.0.
  Versión nueva: sube $Version aquí abajo.
#>
param([switch]$Publicar)
$ErrorActionPreference = 'Stop'

$Version = '1.0.0'

$root = $PSScriptRoot
$dist = Join-Path $root 'dist'
$build = Join-Path $root 'build'
$apk = Join-Path $dist "K-Lab-$Version.apk"
# 1.2.3 → 10203: Android solo instala una actualización con un código mayor.
$parts = $Version.Split('.')
$code = [int]$parts[0] * 10000 + [int]$parts[1] * 100 + [int]$parts[2]

function Run([string]$exe, [string[]]$arguments) {
	& $exe @arguments
	if ($LASTEXITCODE -ne 0) { throw "$exe terminó con código $LASTEXITCODE" }
}

# Las direcciones de cada uno no van al repo: direcciones.ejemplo.json
$direcciones = Join-Path $root 'direcciones.json'
if (-not (Test-Path $direcciones)) { throw "Falta ${direcciones}: copia direcciones.ejemplo.json y pon las tuyas" }
$dir = Get-Content $direcciones -Raw -Encoding UTF8 | ConvertFrom-Json
if (-not $dir.fuera) { throw "Falta «fuera» en $direcciones" }

& {
	$jdk = [Environment]::GetEnvironmentVariable('JAVA_HOME', 'User')
	if (-not $jdk) { $jdk = $env:JAVA_HOME }
	if (-not $jdk) { $jdk = Join-Path $env:LOCALAPPDATA 'Programs\jdk-17' }
	$sdk = [Environment]::GetEnvironmentVariable('ANDROID_HOME', 'User')
	if (-not $sdk) { $sdk = $env:ANDROID_HOME }
	if (-not $sdk) { $sdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
	$bt = Join-Path $sdk 'build-tools\36.0.0'
	$platform = Join-Path $sdk 'platforms\android-34\android.jar'
	foreach ($need in @("$jdk\bin\javac.exe", "$bt\aapt2.exe", $platform)) { if (-not (Test-Path $need)) { throw "Falta $need" } }
	$env:JAVA_HOME = $jdk
	$env:PATH = "$jdk\bin;$env:PATH"

	if (Test-Path $build) { Remove-Item -Recurse -Force $build }
	New-Item -ItemType Directory -Force "$build\gen", "$build\classes", "$build\dex", $dist | Out-Null

	Write-Host '== Recursos ==' -ForegroundColor Cyan
	Copy-Item -Recurse "$root\res" "$build\res"
	$url = { param($u) if ($u) { [Security.SecurityElement]::Escape($u.TrimEnd('/') + '/') } }
	[IO.File]::WriteAllText("$build\res\values\direcciones.xml", "<resources><string name=`"casa`">$(& $url $dir.casa)</string><string name=`"fuera`">$(& $url $dir.fuera)</string></resources>", (New-Object Text.UTF8Encoding $false))
	Run "$bt\aapt2.exe" @('compile', '--dir', "$build\res", '-o', "$build\res.zip")
	Run "$bt\aapt2.exe" @('link', '-o', "$build\base.apk", '-I', $platform, '--manifest', "$root\AndroidManifest.xml",
		'-A', "$root\assets", '--java', "$build\gen", '--min-sdk-version', '26', '--target-sdk-version', '34',
		'--version-code', "$code", '--version-name', $Version, "$build\res.zip")

	Write-Host '== Java ==' -ForegroundColor Cyan
	$sources = @(Get-ChildItem -Recurse "$root\src", "$build\gen" -Filter *.java | ForEach-Object { $_.FullName })
	Run 'javac' (@('-encoding', 'UTF-8', '-source', '11', '-target', '11', '-nowarn', '-Xlint:-options',
		'-classpath', $platform, '-d', "$build\classes") + $sources)

	Write-Host '== Dex ==' -ForegroundColor Cyan
	$classes = @(Get-ChildItem -Recurse "$build\classes" -Filter *.class | ForEach-Object { $_.FullName })
	Run "$bt\d8.bat" (@('--release', '--min-api', '26', '--lib', $platform, '--output', "$build\dex") + $classes)

	Write-Host '== Empaquetado ==' -ForegroundColor Cyan
	Copy-Item "$build\base.apk" "$build\unsigned.apk"
	Push-Location "$build\dex"
	try { Run 'jar' @('uf', "$build\unsigned.apk", 'classes.dex') } finally { Pop-Location }
	Run "$bt\zipalign.exe" @('-f', '-p', '4', "$build\unsigned.apk", "$build\aligned.apk")

	Write-Host '== Firma ==' -ForegroundColor Cyan
	$keyDir = Join-Path $root 'keystore'
	$keystore = Join-Path $keyDir 'klab.jks'
	$passFile = "$keystore.password.txt"
	if (-not (Test-Path $keystore)) {
		New-Item -ItemType Directory -Force $keyDir | Out-Null
		$password = -join ((48..57) + (65..90) + (97..122) | Get-Random -Count 24 | ForEach-Object { [char]$_ })
		[IO.File]::WriteAllText($passFile, $password, (New-Object Text.UTF8Encoding $false))
		Run 'keytool' @('-genkeypair', '-keystore', $keystore, '-alias', 'klab', '-keyalg', 'RSA', '-keysize', '2048',
			'-validity', '10000', '-storepass', $password, '-keypass', $password, '-dname', 'CN=Kobayashi82, O=K-Lab')
		Write-Host "  Firma nueva: $keystore (guárdala en Vaultwarden con $passFile)" -ForegroundColor Yellow
	}
	$password = (Get-Content $passFile -Raw).Trim()
	Run "$bt\apksigner.bat" @('sign', '--ks', $keystore, '--ks-key-alias', 'klab', '--ks-pass', "pass:$password",
		'--key-pass', "pass:$password", '--out', $apk, "$build\aligned.apk")
	Run "$bt\apksigner.bat" @('verify', $apk)
	Remove-Item "$apk.idsig" -ErrorAction SilentlyContinue
	Remove-Item -Recurse -Force $build
	Write-Host "Compilado: K-Lab $Version (código $code) -> $apk ($([Math]::Round((Get-Item $apk).Length / 1KB)) KB)" -ForegroundColor Green
}

if ($Publicar) {
	# K-Lab la sirve en /app/K-Lab.apk (app\src\web.rs) y avisa dentro de la app cuando hay una más nueva.
	$out = Join-Path $root '..\datos\android'
	New-Item -ItemType Directory -Force $out | Out-Null
	Copy-Item $apk (Join-Path $out 'K-Lab.apk') -Force
	[IO.File]::WriteAllText((Join-Path $out 'version.json'), (@{ version = $Version } | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding $false))
	Write-Host "Publicada: K-Lab $Version, en Ajustes -> Acceso" -ForegroundColor Green
}
