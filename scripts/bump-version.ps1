#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Bump the workspace package version across all Rektor crates.

.DESCRIPTION
  Sets [workspace.package].version in the root Cargo.toml and ensures every
  crates/*/Cargo.toml inherits it via `version = { workspace = true }`.
  Optionally writes the matching `v*` tag instructions.

.PARAMETER Version
  Semver without a leading v (e.g. 0.1.2). A leading v is stripped if present.

.PARAMETER DryRun
  Print planned edits without writing files.

.EXAMPLE
  .\scripts\bump-version.ps1 0.1.2
  .\scripts\bump-version.ps1 -Version 0.1.2 -DryRun
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Version,

    [switch]$DryRun
)

$ErrorActionPreference = "Stop"

$Version = $Version.Trim()
if ($Version.StartsWith("v") -or $Version.StartsWith("V")) {
    $Version = $Version.Substring(1)
}

if ($Version -notmatch '^\d+\.\d+\.\d+([.-][0-9A-Za-z.-]+)?$') {
    Write-Error "Version must look like 0.1.2 (got: $Version)"
}

$root = Resolve-Path (Join-Path $PSScriptRoot "..")
$rootToml = Join-Path $root "Cargo.toml"
$crateTomls = Get-ChildItem -Path (Join-Path $root "crates") -Filter Cargo.toml -Recurse

function Set-WorkspacePackageVersion {
    param([string]$Path, [string]$NewVersion)

    $text = Get-Content -Raw -LiteralPath $Path
    if ($text -notmatch '(?ms)\[workspace\.package\]') {
        Write-Error "No [workspace.package] table in $Path"
    }

    if ($text -match '(?ms)(\[workspace\.package\][^\[]*?)^version\s*=\s*"[^"]*"') {
        $updated = [regex]::Replace(
            $text,
            '(?ms)(\[workspace\.package\][^\[]*?)^version\s*=\s*"[^"]*"',
            { param($m) $m.Groups[1].Value + "version = `"$NewVersion`"" },
            1
        )
    }
    else {
        $updated = [regex]::Replace(
            $text,
            '(?m)^(\[workspace\.package\]\s*\r?\n)',
            "`$1version = `"$NewVersion`"`n",
            1
        )
    }

    if ($updated -eq $text -and $text -notmatch "(?m)^version\s*=\s*`"$([regex]::Escape($NewVersion))`"") {
        Write-Error "Failed to set workspace.package version in $Path"
    }
    return $updated
}

function Set-CrateWorkspaceVersion {
    param([string]$Path)

    $text = Get-Content -Raw -LiteralPath $Path
    if ($text -notmatch '(?ms)\[package\]') {
        Write-Error "No [package] table in $Path"
    }

    if ($text -match '(?m)^version\s*=\s*\{\s*workspace\s*=\s*true\s*\}') {
        return $text
    }

    if ($text -match '(?m)^version\s*=\s*"[^"]*"') {
        return [regex]::Replace(
            $text,
            '(?m)^version\s*=\s*"[^"]*"',
            'version = { workspace = true }',
            1
        )
    }

    return [regex]::Replace(
        $text,
        '(?m)^(\[package\]\s*\r?\n)',
        "`$1version = { workspace = true }`n",
        1
    )
}

$rootNext = Set-WorkspacePackageVersion -Path $rootToml -NewVersion $Version
Write-Host "root Cargo.toml -> version = `"$Version`""

$crateUpdates = @()
foreach ($toml in $crateTomls) {
    $next = Set-CrateWorkspaceVersion -Path $toml.FullName
    $crateUpdates += [pscustomobject]@{ Path = $toml.FullName; Text = $next }
    Write-Host ("{0} -> version = {{ workspace = true }}" -f ($toml.FullName.Substring($root.Path.Length + 1)))
}

if ($DryRun) {
    Write-Host "Dry run only; no files written."
    Write-Host "Tag when ready: git tag v$Version && git push origin v$Version"
    exit 0
}

Set-Content -LiteralPath $rootToml -Value $rootNext -NoNewline
foreach ($item in $crateUpdates) {
    Set-Content -LiteralPath $item.Path -Value $item.Text -NoNewline
}

Write-Host ""
Write-Host "Bumped workspace to $Version."
Write-Host "Commit, then: git tag v$Version && git push origin v$Version"
