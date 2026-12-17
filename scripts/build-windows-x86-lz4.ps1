# The MSYS2 mingw32 repository no longer publishes mingw-w64-i686-lz4, so the
# Windows x86 build supplies the same static library from the pinned upstream
# lz4 release. Run with an MSYS2 root that already has mingw-w64-i686-gcc.
param(
  [Parameter(Mandatory = $true)]
  [string]$Msys2Root,
  [string]$DestinationRoot = '',
  [string]$Version = '1.11.1',
  [string]$Sha256 = '683fed08a844ad012196381e40badf80c0bbe4962959761416d41c9e67d77ec7'
)

$ErrorActionPreference = 'Stop'
$msys = (Resolve-Path $Msys2Root).Path
if (-not $DestinationRoot) { $DestinationRoot = $msys }
$destination = (Resolve-Path $DestinationRoot).Path

$gcc = Join-Path $msys 'mingw32\bin\i686-w64-mingw32-gcc.exe'
$ar = Join-Path $msys 'mingw32\bin\ar.exe'
if (-not (Test-Path $gcc)) { throw "i686 gcc was not found at $gcc" }
if (-not (Test-Path $ar)) { throw 'i686 binutils ar was not found' }

$tempBase = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [System.IO.Path]::GetTempPath() }
$work = Join-Path $tempBase "proxmark-lz4-$Version"
if (Test-Path $work) { Remove-Item -LiteralPath $work -Recurse -Force }
New-Item -ItemType Directory -Force $work | Out-Null

$archive = Join-Path $work "lz4-$Version.tar.gz"
$url = "https://github.com/lz4/lz4/releases/download/v$Version/lz4-$Version.tar.gz"
Write-Host "Downloading lz4 $Version source..."
Invoke-WebRequest -UseBasicParsing $url -OutFile $archive

$actual = (Get-FileHash -Algorithm SHA256 $archive).Hash.ToLowerInvariant()
if ($actual -ne $Sha256.ToLowerInvariant()) {
  throw "lz4 source checksum mismatch: expected=$Sha256 actual=$actual"
}

$tar = Join-Path $env:SystemRoot 'System32\tar.exe'
if (-not (Test-Path $tar)) { $tar = 'tar' }
& $tar -xzf $archive -C $work
if ($LASTEXITCODE -ne 0) { throw "Could not extract $archive" }

$lib = Join-Path $work "lz4-$Version\lib"
if (-not (Test-Path (Join-Path $lib 'lz4frame.c'))) { throw "lz4 source is missing at $lib" }

# The compiler and binutils wrappers need their MSYS2 runtime DLLs on PATH.
$env:PATH = "$msys\mingw32\bin;$msys\ucrt64\bin;$msys\usr\bin;$env:PATH"

Push-Location $lib
try {
  & $gcc -O3 -DXXH_NAMESPACE=LZ4_ -I. -c lz4.c lz4hc.c lz4frame.c xxhash.c lz4file.c
  if ($LASTEXITCODE -ne 0) { throw 'Failed to compile lz4 for i686' }

  $built = Join-Path $work 'liblz4.a'
  & $ar rcs $built lz4.o lz4hc.o lz4frame.o xxhash.o lz4file.o
  if ($LASTEXITCODE -ne 0) { throw 'Failed to archive liblz4.a for i686' }
} finally {
  Pop-Location
}

$libDir = Join-Path $destination 'mingw32\lib'
$includeDir = Join-Path $destination 'mingw32\include'
New-Item -ItemType Directory -Force $libDir, $includeDir | Out-Null
Copy-Item (Join-Path $work 'liblz4.a') (Join-Path $libDir 'liblz4.a') -Force
Get-ChildItem $lib -Filter '*.h' | ForEach-Object {
  Copy-Item $_.FullName (Join-Path $includeDir $_.Name) -Force
}
Write-Host "Installed lz4 $Version static library and headers for i686 under $destination"
