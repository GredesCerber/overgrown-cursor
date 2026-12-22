# Fast check: format, lint, tests. Exit code 0 means all passed.
Set-Location (Split-Path $PSScriptRoot)
$steps = @(
    @('fmt', '--all', '--', '--check'),
    @('clippy', '--locked', '-j', '2', '--all-targets', '--quiet', '--', '-D', 'warnings'),
    @('test', '--locked', '-j', '2', '--quiet')
)
foreach ($step in $steps) {
    & cargo @step
    if ($LASTEXITCODE -ne 0) { Write-Host "FAILED: cargo $step"; exit 1 }
}
Write-Host 'check: ok'
