# spec 42 Phase 0: set the extractor endpoint for this process only, then run run.py.
# The API key is typed masked each time and never written to a file.
# Usage: ./measure/spec42_phase0/run.ps1 -BaseUrl <url> -Model <name> summary [--max-turns 5]
param(
    [Parameter(Mandatory = $true)][string]$BaseUrl,
    [Parameter(Mandatory = $true)][string]$Model,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest
)
$secure = Read-Host -AsSecureString "API key (not saved)"
$key = [System.Net.NetworkCredential]::new('', $secure).Password
$old = @{ u = $env:SPEC42_BASE_URL; m = $env:SPEC42_MODEL; k = $env:SPEC42_API_KEY }
try {
    $env:SPEC42_BASE_URL = $BaseUrl
    $env:SPEC42_MODEL = $Model
    $env:SPEC42_API_KEY = $key
    python -I (Join-Path $PSScriptRoot 'run.py') @Rest
}
finally {
    $env:SPEC42_BASE_URL = $old.u
    $env:SPEC42_MODEL = $old.m
    $env:SPEC42_API_KEY = $old.k
}
