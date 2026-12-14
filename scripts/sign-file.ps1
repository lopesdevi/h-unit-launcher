<#
  Called by the Tauri bundler through bundle.windows.signCommand for every binary it
  signs (application executable after the bundle-type patch, NSIS installer). Signing
  inside the bundler keeps the order right: patch, Authenticode, then the updater
  signature over the final installer.

  SIGNING_PROVIDER
    thumbprint  certificate in the runner store, selected by CERT_HASH (hardware token,
                SSL.com eSigner CKA, other CSP/KSP reachable by SignTool)
    signpath    SignPath.io / SignPath Foundation through the SignPath PowerShell module
    trace       local verification only: records path and SHA-256, signs nothing
#>
param([Parameter(Mandatory)] [string] $Path)
$ErrorActionPreference = 'Stop'
$file = (Resolve-Path -LiteralPath $Path).Path

switch ($env:SIGNING_PROVIDER) {
  'thumbprint' {
    & (Join-Path $PSScriptRoot 'sign.ps1') -Mode sign -Files $file
  }
  'signpath' {
    foreach ($name in 'SIGNPATH_API_TOKEN', 'SIGNPATH_ORGANIZATION_ID', 'SIGNPATH_PROJECT_SLUG', 'SIGNPATH_SIGNING_POLICY_SLUG') {
      if (![Environment]::GetEnvironmentVariable($name)) { throw "$name is not set." }
    }
    if (!(Get-Module -ListAvailable -Name SignPath)) {
      Install-Module -Name SignPath -Scope CurrentUser -Force -AllowClobber
    }
    $signed = "$file.signed"
    Submit-SigningRequest `
      -InputArtifactPath $file `
      -ApiToken $env:SIGNPATH_API_TOKEN `
      -OrganizationId $env:SIGNPATH_ORGANIZATION_ID `
      -ProjectSlug $env:SIGNPATH_PROJECT_SLUG `
      -SigningPolicySlug $env:SIGNPATH_SIGNING_POLICY_SLUG `
      -OutputArtifactPath $signed `
      -WaitForCompletion
    Move-Item -LiteralPath $signed -Destination $file -Force
    & (Join-Path $PSScriptRoot 'sign.ps1') -Mode verify -Files $file
  }
  'trace' {
    if (!$env:SIGN_TRACE_LOG) { throw 'SIGN_TRACE_LOG is not set.' }
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLower()
    Add-Content -LiteralPath $env:SIGN_TRACE_LOG -Value "$hash`t$file" -Encoding utf8
  }
  default { throw "Unknown SIGNING_PROVIDER '$($env:SIGNING_PROVIDER)'." }
}
