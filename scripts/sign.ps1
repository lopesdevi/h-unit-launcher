<#
  Authenticode for the release pipeline.

  -Mode sign    Signs each file with the certificate selected by CERT_HASH (SHA-1 thumbprint)
                from the runner's certificate store. The private key stays in the store's
                provider (hardware token, cloud HSM client such as SSL.com eSigner CKA, or
                any CSP/KSP SignTool can reach). SHA-256 file digest, RFC 3161 timestamp.
  -Mode verify  Requires a valid chain, an RFC 3161 timestamp, a SHA-256 file digest and,
                when EXPECTED_SIGNER is set, that subject in the signer certificate.

  Self-signed certificates are rejected by the verify step because the chain must be trusted.
#>
param(
  [Parameter(Mandatory)] [ValidateSet('sign', 'verify')] [string] $Mode,
  [Parameter(Mandatory)] [string[]] $Files
)
$ErrorActionPreference = 'Stop'

function Find-SignTool {
  $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
  $tool = Get-ChildItem -Path $kits -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.Directory.Name -eq 'x64' } |
    Sort-Object { [version]($_.Directory.Parent.Name -replace '[^0-9.]', '') } -Descending |
    Select-Object -First 1
  if (!$tool) { throw 'SignTool (Windows SDK) not found on this runner.' }
  return $tool.FullName
}

$signtool = Find-SignTool
$timestamp = if ($env:TIMESTAMP_URL) { $env:TIMESTAMP_URL } else { 'http://timestamp.digicert.com' }

foreach ($file in $Files) {
  $path = (Resolve-Path -LiteralPath $file).Path
  if ($Mode -eq 'sign') {
    if ($env:CERT_HASH -notmatch '^[A-Fa-f0-9]{40}$') { throw 'CERT_HASH must be the 40-digit SHA-1 thumbprint.' }
    & $signtool sign /sha1 $env:CERT_HASH /fd sha256 /tr $timestamp /td sha256 /d 'H-Unit Launcher' $path
    if ($LASTEXITCODE) { throw "SignTool failed for $path" }
  }

  & $signtool verify /pa /tw /v $path | Tee-Object -Variable report | Out-Null
  if ($LASTEXITCODE) { throw "SignTool verification failed for $path" }
  $text = $report -join "`n"
  if ($text -notmatch 'Hash of file \(sha256\)') { throw "File digest is not SHA-256: $path" }
  if ($text -notmatch 'The signature is timestamped') { throw "Missing RFC 3161 timestamp: $path" }

  $signature = Get-AuthenticodeSignature -LiteralPath $path
  if ($signature.Status -ne 'Valid') { throw "Authenticode status $($signature.Status) for $path" }
  if (!$signature.TimeStamperCertificate) { throw "Timestamp certificate missing for $path" }
  if ($env:CERT_HASH -and $Mode -eq 'sign' -and $signature.SignerCertificate.Thumbprint -ne $env:CERT_HASH.ToUpper()) {
    throw "Unexpected signer for $path"
  }
  if ($env:EXPECTED_SIGNER -and $signature.SignerCertificate.Subject -notlike "*$($env:EXPECTED_SIGNER)*") {
    throw "Signer subject '$($signature.SignerCertificate.Subject)' does not contain '$($env:EXPECTED_SIGNER)'"
  }
  Write-Host "OK $([IO.Path]::GetFileName($path)) · $($signature.SignerCertificate.Subject) · timestamp $($signature.TimeStamperCertificate.Subject)"
}
