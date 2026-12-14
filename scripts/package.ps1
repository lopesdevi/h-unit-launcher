$ErrorActionPreference='Stop'
$version=$env:GITHUB_REF_NAME.Substring(1)
$release=Join-Path $env:CARGO_TARGET_DIR 'release'
$setup="H-Unit Launcher_${version}_x64-setup.exe"
if(Test-Path artifacts){throw 'Use a clean checkout'}
New-Item -ItemType Directory artifacts | Out-Null
Copy-Item -LiteralPath "$release/h-unit-launcher.exe" -Destination 'artifacts/H-Unit Launcher.exe'
Copy-Item -LiteralPath "$release/bundle/nsis/$setup","$release/bundle/nsis/$setup.sig" -Destination artifacts
if($env:AUTHENTICODE -eq 'true'){
  $tool=Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1
  if(!$tool){throw "Windows SDK SignTool missing"}
  foreach($file in Get-ChildItem artifacts/*.exe){
    & $tool.FullName verify /pa /all /tw /v $file.FullName
    if($LASTEXITCODE){throw 'SignTool validation failed'}
    $sig=Get-AuthenticodeSignature -LiteralPath $file.FullName
    if($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Thumbprint -ne $env:CERT_HASH -or !$sig.TimeStamperCertificate){throw "Invalid signature on $file"}
  }
}
$env:HUNIT_QA_INSTALLER=(Resolve-Path "artifacts/$setup").Path
Remove-Item Env:HUNIT_QA_PUBLIC -ErrorAction SilentlyContinue
cargo test --locked --manifest-path src-tauri/Cargo.toml --test update_signature -- --ignored
if($LASTEXITCODE){throw 'Updater artifact verification failed'}
$signature=(Get-Content -LiteralPath "artifacts/$setup.sig" -Raw).Trim()
if(!$signature){throw 'Missing update signature'}
$url="https://github.com/$env:GITHUB_REPOSITORY/releases/download/$env:GITHUB_REF_NAME/"+$setup.Replace(' ','.')
$notes=(Get-Content CHANGELOG.md -Raw).Split("## ",[StringSplitOptions]::None)[1].Trim()
@{version=$version;notes=$notes;size=(Get-Item -LiteralPath "artifacts/$setup").Length;pub_date=[DateTime]::UtcNow.ToString('o');platforms=@{'windows-x86_64'=@{signature=$signature;url=$url}}} | ConvertTo-Json -Depth 5 | Set-Content artifacts/latest.json -Encoding utf8
Get-ChildItem artifacts -File | Where-Object {$_.Name.Contains(' ')} | Rename-Item -NewName {$_.Name.Replace(' ','.')}
Get-ChildItem artifacts -File | Get-FileHash -Algorithm SHA256 | ForEach-Object { $_.Hash.ToLower()+"  "+(Split-Path $_.Path -Leaf) } | Set-Content artifacts/SHA256SUMS.txt -Encoding ascii
gh release create $env:GITHUB_REF_NAME --draft --verify-tag --generate-notes --title "H-Unit Launcher $version" (Get-ChildItem artifacts -File).FullName
if($LASTEXITCODE){throw "Release failed"}
