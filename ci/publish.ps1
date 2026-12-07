# A new version in tauri.conf.json becomes a real release: the app's "Check for updates" button finds it.
$v = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
gh release view "v$v" *> $null
if ($LASTEXITCODE -ne 0) {
  $setup = Get-Item dist/Zapret-Manager-Setup.exe
  $hash = (Get-FileHash $setup.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  $notes = Get-Content RELEASE_NOTES.md -Raw
  [ordered]@{ tag = "v$v"; size = $setup.Length; sha256 = $hash; notes = $notes } | ConvertTo-Json | Set-Content latest.json -Encoding utf8NoBOM
  Get-Content latest.json
  gh release create "v$v" dist/Zapret-Manager-Setup.exe latest.json --title "Zapret Manager $v" --notes-file RELEASE_NOTES.md --latest --target $env:GITHUB_SHA
  exit $LASTEXITCODE
}
# Same version again: only a test build, it never reaches users.
$installer = Get-ChildItem src-tauri/target/release/bundle/nsis/*-setup.exe | Select-Object -First 1
if (-not $installer) { throw 'Installer not found' }
Copy-Item $installer.FullName Zapret-Manager-Test-Setup.exe
gh release create "test-$env:GITHUB_RUN_NUMBER" Zapret-Manager-Test-Setup.exe --prerelease --title "Тестовая версия $env:GITHUB_RUN_NUMBER" --notes "Тестовая сборка. Сначала проверь на своём компьютере."
exit $LASTEXITCODE
