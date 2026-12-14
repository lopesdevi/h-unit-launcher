# Collects the release artifacts, verifies Authenticode and the updater signature,
# writes latest.json and SHA256SUMS.txt, then uploads everything to a DRAFT release.
$ErrorActionPreference = 'Stop'
$version = $env:GITHUB_REF_NAME.Substring(1)
$release = Join-Path $env:CARGO_TARGET_DIR 'release'
$setup = "H-Unit Launcher_${version}_x64-setup.exe"
if (Test-Path artifacts) { throw 'Use a clean checkout' }
New-Item -ItemType Directory artifacts | Out-Null
Copy-Item -LiteralPath "$release/h-unit-launcher.exe" -Destination 'artifacts/H-Unit Launcher.exe'
Copy-Item -LiteralPath "$release/bundle/nsis/$setup", "$release/bundle/nsis/$setup.sig" -Destination artifacts

$signed = $env:SIGNING_PROVIDER -in 'thumbprint', 'signpath'
if ($signed) {
  & (Join-Path $PSScriptRoot 'sign.ps1') -Mode verify -Files 'artifacts/H-Unit Launcher.exe', "artifacts/$setup"
}

# The updater signature must cover the final installer bytes and carry this version.
$env:HUNIT_QA_INSTALLER = (Resolve-Path "artifacts/$setup").Path
Remove-Item Env:HUNIT_QA_PUBLIC -ErrorAction SilentlyContinue
cargo test --locked --manifest-path src-tauri/Cargo.toml --test update_signature -- --ignored
if ($LASTEXITCODE) { throw 'Updater artifact verification failed' }

$signature = (Get-Content -LiteralPath "artifacts/$setup.sig" -Raw).Trim()
if (!$signature) { throw 'Missing update signature' }
$url = "https://github.com/$env:GITHUB_REPOSITORY/releases/download/$env:GITHUB_REF_NAME/" + $setup.Replace(' ', '.')
$notes = (Get-Content CHANGELOG.md -Raw -Encoding utf8).Split('## ', [StringSplitOptions]::None)[1].Trim()
$latest = [ordered]@{
  version   = $version
  notes     = $notes
  size      = (Get-Item -LiteralPath "artifacts/$setup").Length
  pub_date  = [DateTime]::UtcNow.ToString('o')
  platforms = @{ 'windows-x86_64' = @{ signature = $signature; url = $url } }
}
$latest | ConvertTo-Json -Depth 5 | Set-Content artifacts/latest.json -Encoding utf8

# Attach the signed catalog when the catalog branch exists and its signature verifies.
$catalog = "https://raw.githubusercontent.com/$env:GITHUB_REPOSITORY/catalog/catalog.json"
try {
  Invoke-WebRequest -Uri $catalog -OutFile artifacts/catalog.json -UseBasicParsing
  node scripts/catalog.mjs --verify-envelope artifacts/catalog.json
  if ($LASTEXITCODE) { throw 'Published catalog failed verification' }
} catch {
  Remove-Item artifacts/catalog.json -ErrorAction SilentlyContinue
  Write-Warning "Signed catalog not attached: $_"
}

Get-ChildItem artifacts -File | Where-Object { $_.Name.Contains(' ') } | Rename-Item -NewName { $_.Name.Replace(' ', '.') }
Get-ChildItem artifacts -File | Get-FileHash -Algorithm SHA256 |
  ForEach-Object { $_.Hash.ToLower() + '  ' + (Split-Path $_.Path -Leaf) } |
  Set-Content artifacts/SHA256SUMS.txt -Encoding ascii

$title = "H-Unit Launcher $version" + $(if ($signed) { '' } else { ' (sem Authenticode)' })
gh release create $env:GITHUB_REF_NAME --draft --verify-tag --notes $notes --title $title (Get-ChildItem artifacts -File).FullName
if ($LASTEXITCODE) { throw 'Release failed' }
