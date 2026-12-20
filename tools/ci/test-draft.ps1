#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$EvidenceRoot)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$base = (Get-Item -LiteralPath $EvidenceRoot).FullName
if ([IO.Path]::GetRelativePath($repo,$base) -notmatch '^\.local-artifacts\\phase2b-[a-z0-9-]+$') {
    throw 'Use an ignored .local-artifacts/phase2b-* directory with a tools subdirectory'
}
$tools = "$base/tools"
$verify = "$PSScriptRoot/verify-draft.ps1"
$dir = (New-Item -ItemType Directory -Path "$base/cases-$([guid]::NewGuid().ToString('N'))").FullName
$original = [IO.File]::ReadAllText("$repo/docs/ci/drafts/windows-core.draft.yml.txt").Replace("`r`n","`n")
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
Test-Case missing '' '' 'Missing draft'
Test-Case malformed 'contents: read' 'contents: [' 'Invalid YAML'
Test-Case duplicate 'contents: read' "contents: read`n  contents: write" 'Duplicate key'
Test-Case anchor 'contents: read' 'contents: &permission read' 'Unsupported node'
Test-Case automatic 'workflow_dispatch:' 'pull_request_target:' 'Unexpected key'
Test-Case job-write '    runs-on:' "    permissions: { contents: write }`n    runs-on:" 'Unexpected keys'
Test-Case token 'persist-credentials: false' 'persist-credentials: true' 'Unexpected value'
Test-Case branch '${{ github.sha }}' 'main' 'Unexpected value'
Test-Case mutable '3d3c42e5aac5ba805825da76410c181273ba90b1' 'v7' 'Unexpected value'
Test-Case runner 'windows-2025' 'self-hosted' 'Unexpected value'
Test-Case timeout 'timeout-minutes: 120' 'timeout-minutes: 360' 'Unexpected value'
Test-Case upload '    steps:' "    steps:`n      - uses: actions/upload-artifact@v4`n        with: { path: '**' }" 'Unexpected steps'
Test-Case desktop '-Suite Core' '-Suite All' 'Unreviewed commands'
Test-Case ignored '      - name: Verify Core' "      - name: Verify Core`n        continue-on-error: true" 'Unexpected keys'
Test-Case skipped '      - name: Verify tooling' "      - name: Verify tooling`n        if: false" 'Unexpected keys'
Test-Case masked "          exit `$LASTEXITCODE`n`n      - name: Verify Core" "          exit 0`n`n      - name: Verify Core" 'Unreviewed commands'
Test-Case omitted 'pwsh -NoProfile -File scripts/test-verification.ps1' 'Write-Host PASS' 'Unreviewed commands'
Test-Case path 'scripts/verify-local.ps1' 'scripts/missing.ps1' 'Unreviewed commands'
Test-Case no-validator '' '' 'Missing or unapproved tool actionlint' $dir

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
$actual = Get-Content -Raw -LiteralPath "$dir/args.json" | ConvertFrom-Json
if ($code -ne 23 -or 'PASS' -cnotin $output -or 'Validator exit 23' -cnotin $output -or
    $actual.Count -ne 3 -or $actual[0] -cne '-verbose' -or $actual[1] -cne '-no-color' -or !$item.Equals($actual[2])) {
    throw "Stub argument or exit mismatch $code"
}
$results.Add(@{case='stub'; arguments=$actual; exit=$code; expected=23})
$results | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$dir/results.json"
Write-Host "1 positive and $($results.Count-1) negative cases passed"
