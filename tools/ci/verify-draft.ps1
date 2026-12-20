#requires -Version 7.6
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ToolDirectory,
    [string]$Draft = "$PSScriptRoot/../../docs/ci/drafts/windows-core.draft.yml.txt"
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
$path = [IO.Path]::GetFullPath($Draft)
if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw 'Missing draft' }
$hash = (Get-FileHash -LiteralPath $path).Hash
$text = $utf8.GetString([IO.File]::ReadAllBytes($path))
if (!$text.StartsWith('# NOT ACTIVATED.')) { throw 'Missing inert label' }
$stream = [YamlDotNet.RepresentationModel.YamlStream]::new()
try { $stream.Load([IO.StringReader]::new($text)) }
catch { throw "Invalid YAML $($_.Exception.Message)" }
if ($stream.Documents.Count -ne 1) { throw 'Expected one document' }

# SHA-256 of each reviewed YAML literal after YAML line ending and chomping rules.
# Any change to setup, commands, redirection or exit handling requires review.
$name = 'Windows Core/tooling verification'
$steps = @(
    @{ name='Check operator approval against the event and workflow'; 'timeout-minutes'=2
       env=@{ APPROVED_SHA='${{ inputs.approved_sha }}' }
       run='D56EF3E6739A6D93E272E36D42A0EF6A68020AB57561C58D87AE4D936232AC79' }
    @{ name='Check out the event commit'; 'timeout-minutes'=5
       uses='actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1'
       with=@{ ref='${{ github.sha }}'; 'persist-credentials'='false'; 'set-safe-directory'='false'; clean='true' } }
    @{ name='Verify source and prepare isolated dependencies'; 'timeout-minutes'=45
       run='15FEE5F4F4CB6F032EE9300CDB1F9212AFDB8E445E627DE103E334BAC3D5D89D' }
    @{ name='Verify tooling'; 'timeout-minutes'=5
       run='90D85F625D5B35601A796FBF56E024F4F8553B11F91DC380CE6C957DC561932C' }
    @{ name='Verify Core'; 'timeout-minutes'=60
       run='AAABACDEFD4A40EF24734241457C1E21A898ADDDF6BCCA56724974C9C2E309FA' }
)
Assert-Node $stream.Documents[0].RootNode @{
    name=$name
    on=@{ workflow_dispatch=@{ inputs=@{ approved_sha=@{
        description='Owner-reviewed full commit SHA (comparison only)'; required='true'; type='string'
    } } } }
    permissions=@{ contents='read' }
    concurrency=@{ group='f1text-windows-core'; 'cancel-in-progress'='false' }
    defaults=@{ run=@{ shell='pwsh' } }
    jobs=@{ core=@{ name=$name; 'runs-on'='windows-2025'; 'timeout-minutes'=120; steps=$steps } }
} 'workflow'

# Parse referenced files without loading any application or build code.
$required = @{
    'lib/common' = 'New-OwnedDirectory','Get-Sha','Invoke-Attempt'
    'lib/toolchain' = 'Get-RustProfile','Get-NativeProfile'
    'lib/core' = 'Invoke-Core'
}
foreach ($file in 'test-verification','verify-local','lib/common','lib/toolchain','lib/core',
         'lib/desktop','lib/bundle','lib/captures','lib/interaction','lib/scenarios','lib/surfaces') {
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
if ((Get-FileHash -LiteralPath $path).Hash -cne $hash) { throw 'Draft changed during validation' }
Write-Host "Static checks passed SHA256=$hash"
