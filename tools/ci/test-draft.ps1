#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$EvidenceRoot,[Parameter(Mandatory)][string]$ToolDirectory)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$base = (Get-Item -LiteralPath $EvidenceRoot).FullName
if ([IO.Path]::GetRelativePath($repo,$base) -notmatch '^\.local-artifacts\\phase2d3?-[a-z0-9-]+$') {
    throw 'Use an ignored .local-artifacts/phase2d-* or phase2d3-* directory'
}
$tools = (Get-Item -LiteralPath $ToolDirectory).FullName
$verify = "$PSScriptRoot/verify-draft.ps1"
$dir = (New-Item -ItemType Directory -Path "$base/cases-$([guid]::NewGuid().ToString('N'))").FullName
$original = [IO.File]::ReadAllText("$repo/.github/workflows/windows-core.yml").Replace("`r`n","`n")
$results = [Collections.Generic.List[object]]::new()
Write-Host $dir

function Test-Case([string]$label, [string]$from, [string]$to, [string]$diagnostic,
                   [string]$toolPath=$tools, [int]$expected=1) {
    $path = "$dir/$label İzmir & 雪.txt"
    if ($label -ne 'missing') {
        $copy = $original
        if ($from) {
            if ($copy.Split([string[]]@($from),[StringSplitOptions]::None).Count -ne 2) { throw "Mutation target $label" }
            $copy = $copy.Replace($from,$to)
        }
        [IO.File]::WriteAllText($path,$copy)
    }
    $argv = @('-NoProfile','-NonInteractive','-File',$verify,'-ToolDirectory',$toolPath,'-Draft',$path)
    $output = @(& "$PSHOME/pwsh.exe" @argv 2>&1)
    $code = $LASTEXITCODE
    $output | Set-Content -LiteralPath "$dir/$label.log"
    $hash = if (Test-Path -LiteralPath $path) { (Get-FileHash -LiteralPath $path).Hash }
    $results.Add(@{case=$label; arguments=$argv; sha256=$hash; exit=$code; expected=$expected})
    if ($code -ne $expected -or !($output -match $diagnostic)) { throw "$label exit=$code $output" }
    Write-Host "$label exit=$code"
}

Test-Case valid '' '' 'Static checks passed' $tools 0
Test-Case missing '' '' 'Missing workflow'
Test-Case malformed 'contents: read' 'contents: [' 'Invalid YAML'
Test-Case duplicate 'contents: read' "contents: read`n  contents: write" 'Duplicate key'
Test-Case anchor 'contents: read' 'contents: &permission read' 'Unsupported node'
Test-Case automatic 'workflow_dispatch:' 'pull_request_target:' 'Unexpected key'
Test-Case job-write '    runs-on:' "    permissions: { contents: write }`n    runs-on:" 'Unexpected keys'
Test-Case token 'persist-credentials: false' 'persist-credentials: true' 'Unexpected value'
Test-Case branch '${{ github.sha }}' 'main' 'Unexpected value'
Test-Case mutable '3d3c42e5aac5ba805825da76410c181273ba90b1' 'v7' 'Unexpected value'
Test-Case runner 'runs-on: windows-2025' 'runs-on: self-hosted' 'Unexpected value'
Test-Case timeout 'timeout-minutes: 120' 'timeout-minutes: 360' 'Unexpected value'
Test-Case upload '    steps:' "    steps:`n      - uses: actions/upload-artifact@v4`n        with: { path: '**' }" 'Unexpected steps'
Test-Case local-profile 'F1TEXT_WINDOWS_PROFILE: hosted-windows-2025' 'F1TEXT_WINDOWS_PROFILE: local' 'Unexpected value'
Test-Case missing-profile "      F1TEXT_WINDOWS_PROFILE: hosted-windows-2025`n" '' 'Unexpected keys'
Test-Case unguarded-core ' -HostedCore' '' 'Unreviewed commands'
Test-Case desktop '-Suite Core' '-Suite All' 'Unreviewed commands'
Test-Case ignored '      - name: Verify Core' "      - name: Verify Core`n        continue-on-error: true" 'Unexpected keys'
Test-Case skipped '      - name: Verify tooling' "      - name: Verify tooling`n        if: false" 'Unexpected keys'
Test-Case masked "if (`$LASTEXITCODE) { exit `$LASTEXITCODE }`n            Confirm-HostedCore" "exit 0`n            Confirm-HostedCore" 'Unreviewed commands'
Test-Case omitted 'pwsh -NoProfile -File scripts/test-verification.ps1' 'Write-Host PASS' 'Unreviewed commands'
Test-Case path 'scripts/verify-local.ps1' 'scripts/missing.ps1' 'Unreviewed commands'
Test-Case no-validator '' '' 'Missing or unapproved tool actionlint' $dir
Test-Case push 'workflow_dispatch:' 'push:' 'Unexpected key'
Test-Case missing-sha 'required: true' 'required: false' 'Unexpected value'
Test-Case ref-input 'approved_sha:' 'checkout_ref:' 'Unexpected key'
Test-Case direct-input 'Unapproved dispatch' '${{ inputs.approved_sha }}' 'Unreviewed commands'
Test-Case rerun "GITHUB_RUN_ATTEMPT -cne '1'" "GITHUB_RUN_ATTEMPT -cne '2'" 'Unreviewed commands'
Test-Case no-checkout-guard 'Unexpected checkout' 'Ignored checkout' 'Unreviewed commands'
Test-Case setup-path 'tools/ci/prepare.ps1' 'tools/ci/other.ps1' 'Unreviewed commands'
Test-Case write 'contents: read' 'contents: write' 'Unexpected value'
Test-Case second-job 'jobs:' "jobs:`n  extra: {}" 'Unexpected keys'
Test-Case cache '    steps:' "    steps:`n      - uses: actions/cache@v4" 'Unexpected steps'

# A syntactically valid edit to the dependency acquisition command must fail closed.
$copy = (New-Item -ItemType Directory -Path "$dir/helpers/tools/ci").FullName
foreach ($name in 'hosted','bootstrap','prepare','diagnostics','verify-draft') {
    Copy-Item -LiteralPath "$PSScriptRoot/$name.ps1" -Destination $copy
}
$setup = "$copy/bootstrap.ps1"
$body = [IO.File]::ReadAllText($setup)
if (!$body.Contains('--binarysource=clear')) { throw 'Missing binary cache policy' }
[IO.File]::WriteAllText($setup,$body.Replace('--binarysource=clear','--binarysource=default'))
$verify = "$copy/verify-draft.ps1"
Test-Case cache-policy '' '' 'Unreviewed CI helper'
foreach ($name in 'bootstrap','prepare','diagnostics') {
    Copy-Item -LiteralPath "$PSScriptRoot/$name.ps1" -Destination $copy
}
foreach ($name in 'prepare','diagnostics') {
    Add-Content -LiteralPath "$copy/$name.ps1" -Value 'Write-Host unreviewed'
    Test-Case "unreviewed-$name" '' '' 'Unreviewed CI helper'
    Copy-Item -LiteralPath "$PSScriptRoot/$name.ps1" -Destination $copy
}
$shared = (New-Item -ItemType Directory -Path "$dir/helpers/scripts/lib").Parent.FullName
$names = 'lib/core','lib/toolchain','verify-local'
foreach ($name in $names) { Copy-Item -LiteralPath "$repo/scripts/$name.ps1" -Destination "$shared/$name.ps1" }
foreach ($name in $names) {
    Add-Content -LiteralPath "$shared/$name.ps1" -Value 'Write-Host unreviewed'
    Test-Case "unreviewed-$([IO.Path]::GetFileName($name))" '' '' 'Unreviewed CI helper'
    Copy-Item -LiteralPath "$repo/scripts/$name.ps1" -Destination "$shared/$name.ps1"
}
$verify = "$PSScriptRoot/verify-draft.ps1"

# Exercise the real child invocation and logging function with an owned process.
# The normal entrypoint still checks both tool hashes before this additional probe.
@'
param($entry,$tools,$stub,$item)
. $entry -ToolDirectory $tools -Draft $item
Invoke-DraftLint "$PSHOME/pwsh.exe" @('-NoProfile','-File',$stub,'-verbose','-no-color',$item)
'@ | Set-Content -LiteralPath "$dir/probe.ps1"
@'
[IO.File]::WriteAllText("$PSScriptRoot/args.json", (ConvertTo-Json -InputObject $args))
Write-Output PASS
exit 23
'@ | Set-Content -LiteralPath "$dir/stub.ps1"
$item = "$dir/valid İzmir & 雪.txt"
$output = @(& "$PSHOME/pwsh.exe" -NoProfile -File "$dir/probe.ps1" $verify $tools "$dir/stub.ps1" $item 2>&1)
$code = $LASTEXITCODE
$output | Set-Content -LiteralPath "$dir/probe.log"
if ($code -ne 23) { throw "Expected probe exit 23, got $code. See probe.log" }
$actual = Get-Content -Raw -LiteralPath "$dir/args.json" | ConvertFrom-Json
if ($code -ne 23 -or 'PASS' -cnotin $output -or 'Validator exit 23' -cnotin $output -or
    $actual.Count -ne 3 -or $actual[0] -cne '-verbose' -or $actual[1] -cne '-no-color' -or !$item.Equals($actual[2])) {
    throw "Stub argument or exit mismatch $code"
}
$results.Add(@{case='stub'; arguments=$actual; exit=$code; expected=23})
$results | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$dir/results.json"
Write-Host "1 positive and $($results.Count-1) negative cases passed"
