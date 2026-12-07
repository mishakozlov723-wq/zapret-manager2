# Same as scripts/build-installer.mjs: the NSIS package must hold exactly target/release/zapret-manager.exe,
# because the user installer checks the installed exe against that hash.
$ErrorActionPreference = 'Stop'
$v = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
npx tauri bundle --no-binary-patching
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$nsis = "src-tauri/target/release/bundle/nsis/Zapret Manager_${v}_x64-setup.exe"
$probe = Join-Path $env:RUNNER_TEMP 'nsis-probe'
7z x $nsis "-o$probe" -y | Out-Null
$inner = Get-ChildItem $probe -Recurse -Filter zapret-manager.exe -ErrorAction SilentlyContinue | Select-Object -First 1
$app = (Get-FileHash src-tauri/target/release/zapret-manager.exe -Algorithm SHA256).Hash
if (-not $inner) { Write-Warning 'Could not extract the app from NSIS for the hash check' }
elseif ((Get-FileHash $inner.FullName -Algorithm SHA256).Hash -ne $app) { throw 'NSIS package holds a different zapret-manager.exe than target/release' }
else { Write-Host "NSIS app hash matches: $app" }
dotnet publish installer/Setup.csproj -c Release -o dist "-p:Version=$v"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ((Get-Item dist/Zapret-Manager-Setup.exe).Length -lt 1000000) { throw 'Zapret-Manager-Setup.exe is missing or too small' }
