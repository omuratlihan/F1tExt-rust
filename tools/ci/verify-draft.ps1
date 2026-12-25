#requires -Version 7.6
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ToolDirectory,
    [Alias('Draft')][string]$Workflow = "$PSScriptRoot/../../.github/workflows/windows-core.yml"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$utf8 = [Text.UTF8Encoding]::new($false, $true)

function Get-CheckedTool([string]$name, [string]$sha) {
    $path = [IO.Path]::GetFullPath((Join-Path $ToolDirectory $name))
    if (!(Test-Path -LiteralPath $path -PathType Leaf) -or (Get-FileHash -LiteralPath $path).Hash -cne $sha) {
        throw "Missing or unapproved tool $name"
    }
    $path
}

function Invoke-DraftLint([string]$program, [string[]]$arguments) {
    $output = @(& $program @arguments 2>&1)
    $code = $LASTEXITCODE
    $output | ForEach-Object { Write-Host $_ }
    Write-Host "Validator exit $code"
    if ($code -ne 0) { exit $code }
    if (@($output -cmatch '^verbose: Linting ').Count -ne 1 -or
        @($output -cmatch '^verbose: Found total 0 errors in ').Count -ne 1) {
        throw 'Missing single-file lint result'
    }
}

# Only this closed shape is supported. Exact scalar values avoid expression and
# PowerShell interpretation. Use the representation model so on stays a string.
function Assert-Node($node, $expected, [string]$at) {
    if ($null -eq $node -or !$node.Anchor.IsEmpty -or !$node.Tag.IsEmpty) { throw "Unsupported node $at" }
    if ($expected -is [hashtable]) {
        if ($node.NodeType -ne 'Mapping' -or $node.Children.Count -ne $expected.Count) { throw "Unexpected keys $at" }
        foreach ($key in $node.Children.Keys) {
            if ($key.NodeType -ne 'Scalar' -or $key.Style -ne 'Plain' -or !$key.Anchor.IsEmpty -or
                !$key.Tag.IsEmpty -or !([string[]]$expected.Keys).Contains($key.Value)) { throw "Unexpected key $at" }
            Assert-Node $node.Children[$key] $expected[$key.Value] "$at.$($key.Value)"
        }
    } elseif ($expected -is [array]) {
        if ($node.NodeType -ne 'Sequence' -or $node.Children.Count -ne $expected.Count) { throw "Unexpected steps $at" }
        for ($i=0; $i -lt $expected.Count; $i++) { Assert-Node $node.Children[$i] $expected[$i] "$at[$i]" }
    } elseif ($at.EndsWith('.run')) {
        if ($node.NodeType -ne 'Scalar' -or $node.Style -ne 'Literal') { throw "Expected literal $at" }
        $errors = $null
        $null = [Management.Automation.Language.Parser]::ParseInput($node.Value, [ref]$null, [ref]$errors)
        if ($errors) { throw "PowerShell syntax $at" }
        $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($node.Value)))
        if ($digest -cne $expected) { throw "Unreviewed commands $at SHA256=$digest" }
    } elseif ($node.NodeType -ne 'Scalar' -or $node.Style -ne 'Plain' -or !$node.Value.Equals([string]$expected)) {
        throw "Unexpected value $at"
    }
}

$lint = Get-CheckedTool 'actionlint.exe' '54CA21BE3DE4C7CFA26914AA8B61BD76BF573EF3CAAC5F80D110558CDF241718'
$yaml = Get-CheckedTool 'YamlDotNet.dll' '3316B41A0D2717B593774FF04FC0A42E538BEF8E3DBD7B15D22C174A1037481B'
Add-Type -LiteralPath $yaml
$path = [IO.Path]::GetFullPath($Workflow)
if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw 'Missing workflow' }
$hash = (Get-FileHash -LiteralPath $path).Hash
$text = $utf8.GetString([IO.File]::ReadAllBytes($path))
$stream = [YamlDotNet.RepresentationModel.YamlStream]::new()
try { $stream.Load([IO.StringReader]::new($text)) }
catch { throw "Invalid YAML $($_.Exception.Message)" }
if ($stream.Documents.Count -ne 1) { throw 'Expected one document' }

# SHA-256 of each reviewed YAML literal after YAML line ending and chomping rules.
# Any change to setup, commands, redirection or exit handling requires review.
$name = 'Windows Core/tooling verification'
$steps = @(
    @{ name='Check dispatch before checkout'; 'timeout-minutes'=2
       run='CAE5406449629C06E6A42F9160BBBC0E7C36608EC6A1CF84C5E9CE1C1493D5E7' }
    @{ name='Check out the event commit'; 'timeout-minutes'=5
       uses='actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1'
       with=@{ ref='${{ github.sha }}'; 'persist-credentials'='false'; 'set-safe-directory'='false'; clean='true' } }
    @{ name='Verify checkout and prepare isolated dependencies'; 'timeout-minutes'=45
       run='37BBDC5F40AADD6D7D015B9C7DF24D81DFCE6C1A621F5C24F30917981FD0E709' }
    @{ name='Verify tooling'; 'timeout-minutes'=5
       run='2D7D4DD5F3B859DB8A00EFE42EDD15FB12C9A61C03B8D2029DCD88C2681D7A9A' }
    @{ name='Verify Core'; 'timeout-minutes'=60
       run='72CE55218294DE96BE6B2FC08B13CA227D5FF600776A9DD32DD5C9A880F1E8D1' }
)
Assert-Node $stream.Documents[0].RootNode @{
    name=$name
    on=@{ workflow_dispatch=@{ inputs=@{ approved_sha=@{
        description='Owner-reviewed full commit SHA (comparison only)'; required='true'; type='string'
    } } } }
    permissions=@{ contents='read' }
    concurrency=@{ group='f1text-windows-core'; 'cancel-in-progress'='false' }
    defaults=@{ run=@{ shell='pwsh' } }
    jobs=@{ core=@{ name=$name; 'runs-on'='windows-2025'; 'timeout-minutes'=120
        env=@{ F1TEXT_WINDOWS_PROFILE='hosted-windows-2025'; APPROVED_SHA='${{ inputs.approved_sha }}' }; steps=$steps } }
} 'workflow'

# Pin the extracted setup and receipt checks too. Normalize checkout line endings only.
function Assert-CiHelper([string]$file,[string]$expected) {
    $errors = $null
    $null = [Management.Automation.Language.Parser]::ParseFile($file,[ref]$null,[ref]$errors)
    if ($errors) { throw 'Invalid CI helper syntax' }
    $bytes = [IO.File]::ReadAllBytes($file)
    $body = $utf8.GetString($bytes).Replace("`r`n","`n")
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($body))) -cne $expected) {
        throw 'Unreviewed CI helper'
    }
}
Assert-CiHelper "$PSScriptRoot/hosted.ps1" '334B330B7C49E2A45A2D9B3020FFB13439274B88BC8D88A65648DA631C2DB427'
Assert-CiHelper "$PSScriptRoot/bootstrap.ps1" '5D477E244B3F6CC3AD2E6B117B82FBEA2AA4882292FF05F4F08DE566508F4DBA'
Assert-CiHelper "$PSScriptRoot/prepare.ps1" 'A9AFBCA863BADA104BABD84E26DE7F96623814A28B5F26A391994569D2278958'
Assert-CiHelper "$PSScriptRoot/diagnostics.ps1" '25B71527F367E1BB53DC75691AE07D3FC452B7DF2F680EA469E44B5C76978532'
Assert-CiHelper "$repo/scripts/lib/core.ps1" 'C92916438DA89AF308992CDE6D5120E48F030920CF71D43DB23AABC78E1DC5B7'
Assert-CiHelper "$repo/scripts/lib/toolchain.ps1" '68B10E5957106436E2B2E6062987CBFBE51AF3A6E75253B97A45D066EE17F2E9'
Assert-CiHelper "$repo/scripts/verify-local.ps1" '916DF83EA3DCBD6780C18059EDE66815EE7FDC1BB7E56B6FA31A66DFDD3F2FAA'

# Parse referenced files without loading any application or build code.
$required = @{
    'lib/common' = 'New-OwnedDirectory','Get-Sha','Invoke-Attempt'
    'lib/toolchain' = 'Get-RustProfile','Get-NativeProfile','Get-WindowsProfile'
    'lib/core' = 'Invoke-Core'
    'lib/offscreen' = 'Get-OffscreenPlan','Get-OffscreenArguments','Invoke-OffscreenMatrix'
    'lib/notices' = 'Get-CompiledCrates','Read-CrateNotices','Get-ImGuiNotice','Get-ComponentFiles'
}
foreach ($file in 'test-verification','verify-local','verify-offscreen','lib/offscreen','lib/common','lib/toolchain','lib/core',
         'lib/desktop','lib/lease','lib/bundle','lib/captures','lib/interaction','lib/scenarios','lib/surfaces',
         'lib/notices','test-distribution','package-local','verify-artifact') {
    $errors = $null
    $ast = [Management.Automation.Language.Parser]::ParseFile("$repo/scripts/$file.ps1", [ref]$null, [ref]$errors)
    if ($errors) { throw "Missing or invalid script $file" }
    if ($required.ContainsKey($file)) {
        $functions = $ast.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.FunctionDefinitionAst] }
        foreach ($fn in $required[$file]) {
            if ($fn -cnotin $functions.Name) { throw "Missing $fn in $file" }
        }
    }
    if ($file -eq 'test-verification' -and $ast.ParamBlock.Parameters.Count) { throw 'Tooling parameters changed' }
    if ($file -eq 'verify-local') {
        $suite = $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -ceq 'Suite' }
        $options = $suite.Attributes | Where-Object { $_.TypeName.Name -ceq 'ValidateSet' }
        if ('Core' -cnotin $options.PositionalArguments.Value) { throw 'Missing -Suite Core' }
    }
}
if (!(Test-Path -LiteralPath "$repo/scripts/lib/Window.cs" -PathType Leaf)) { throw 'Missing tooling interop' }
Invoke-DraftLint $lint @('-verbose','-no-color',$path)
if ((Get-FileHash -LiteralPath $path).Hash -cne $hash) { throw 'Workflow changed during validation' }
Write-Host "Static checks passed SHA256=$hash"
