#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Bump the workspace version, write CHANGELOG.md, commit, tag, and push.

.DESCRIPTION
  Resolves the next version, refuses unsafe git state, generates a Keep a
  Changelog section from conventional commits since the last v* tag, calls
  bump-version.ps1, updates Cargo.lock, then commits, creates an annotated
  v* tag, and pushes so the GitHub Release workflow can publish.

.PARAMETER Bump
  Semver component to increment. Defaults to patch. Mutually exclusive with Version.

.PARAMETER Version
  Explicit next version without a leading v (e.g. 0.1.2). A leading v is stripped.

.PARAMETER DryRun
  Print the planned release without writing files, committing, tagging, or pushing.

.PARAMETER Yes
  Skip the confirmation prompt.

.EXAMPLE
  .\scripts\release.ps1
  .\scripts\release.ps1 -Bump minor
  .\scripts\release.ps1 -Version 0.1.5
  .\scripts\release.ps1 -DryRun
  .\scripts\release.ps1 -Yes
#>
[CmdletBinding()]
param(
    [ValidateSet("patch", "minor", "major")]
    [string]$Bump = "patch",

    [string]$Version,

    [switch]$DryRun,

    [switch]$Yes
)

$ErrorActionPreference = "Stop"

if ($PSBoundParameters.ContainsKey("Version") -and $PSBoundParameters.ContainsKey("Bump")) {
    Write-Error "Pass either -Version or -Bump, not both."
}

$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location -LiteralPath $root

function Invoke-Git {
    param(
        [Parameter(Mandatory = $true)]
        [string[]]$GitArgs,
        [switch]$AllowFail
    )

    $output = & git @GitArgs 2>&1
    $code = $LASTEXITCODE
    if (-not $AllowFail -and $code -ne 0) {
        $text = ($output | Out-String).Trim()
        if ([string]::IsNullOrWhiteSpace($text)) {
            Write-Error "git $($GitArgs -join ' ') failed with exit code $code"
        }
        Write-Error "git $($GitArgs -join ' ') failed: $text"
    }
    return [pscustomobject]@{
        ExitCode = $code
        Output   = @($output | ForEach-Object { "$_" })
        Text     = (($output | ForEach-Object { "$_" }) -join "`n").Trim()
    }
}

function Get-WorkspaceVersion {
    $toml = Get-Content -Raw -LiteralPath (Join-Path $root "Cargo.toml")
    if ($toml -notmatch '(?ms)\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"') {
        Write-Error "Could not read [workspace.package].version from Cargo.toml"
    }
    return $Matches[1]
}

function ConvertTo-ReleaseVersion {
    param([string]$Value)

    $normalized = $Value.Trim()
    if ($normalized.StartsWith("v") -or $normalized.StartsWith("V")) {
        $normalized = $normalized.Substring(1)
    }
    if ($normalized -notmatch '^\d+\.\d+\.\d+$') {
        Write-Error "Version must look like 0.1.2 (got: $Value)"
    }
    return $normalized
}

function Get-NextVersion {
    param(
        [string]$Current,
        [string]$BumpKind
    )

    if ($Current -notmatch '^(\d+)\.(\d+)\.(\d+)$') {
        Write-Error "Current workspace version must look like 0.1.2 to use -Bump (got: $Current). Pass -Version instead."
    }

    $major = [int]$Matches[1]
    $minor = [int]$Matches[2]
    $patch = [int]$Matches[3]

    switch ($BumpKind) {
        "major" { return "{0}.0.0" -f ($major + 1) }
        "minor" { return "{0}.{1}.0" -f $major, ($minor + 1) }
        default { return "{0}.{1}.{2}" -f $major, $minor, ($patch + 1) }
    }
}

function Get-LatestReleaseTag {
    $tags = (Invoke-Git -GitArgs @("tag", "--list", "v*", "--merged", "HEAD", "--sort=-v:refname")).Output
    foreach ($tag in $tags) {
        $name = $tag.Trim()
        if ($name -match '^v\d+\.\d+\.\d+$') {
            return $name
        }
    }
    return $null
}

function Test-TagExists {
    param([string]$Tag)

    $local = Invoke-Git -GitArgs @("show-ref", "--tags", "--verify", "--quiet", "refs/tags/$Tag") -AllowFail
    if ($local.ExitCode -eq 0) {
        return $true
    }

    $remote = Invoke-Git -GitArgs @("ls-remote", "--tags", "origin", "refs/tags/$Tag")
    return -not [string]::IsNullOrWhiteSpace($remote.Text)
}

function Get-UnreleasedSubjects {
    param([string]$LastTag)

    $range = if ($LastTag) { "$LastTag..HEAD" } else { "HEAD" }
    $log = Invoke-Git -GitArgs @("log", "--no-merges", "--format=%s", $range)
    if ([string]::IsNullOrWhiteSpace($log.Text)) {
        return @()
    }
    return @($log.Output | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
}

function Get-ChangelogGroup {
    param([string]$Subject)

    if ($Subject -match '^(?<type>[A-Za-z]+)(\([^)]+\))?!?: ') {
        switch ($Matches["type"].ToLowerInvariant()) {
            "feat" { return "Features" }
            "fix" { return "Fixes" }
            "perf" { return "Performance" }
            "refactor" { return "Refactors" }
            "docs" { return "Docs" }
            "test" { return "Tests" }
            { $_ -in @("ci", "build", "chore") } { return "Maintenance" }
        }
    }
    return "Other"
}

function New-ChangelogSection {
    param(
        [string]$ReleaseVersion,
        [string[]]$Subjects
    )

    $order = @(
        "Features",
        "Fixes",
        "Performance",
        "Refactors",
        "Docs",
        "Tests",
        "Maintenance",
        "Other"
    )
    $groups = [ordered]@{}
    foreach ($name in $order) {
        $groups[$name] = New-Object System.Collections.Generic.List[string]
    }

    foreach ($subject in $Subjects) {
        $group = Get-ChangelogGroup -Subject $subject
        $groups[$group].Add($subject)
    }

    $date = Get-Date -Format "yyyy-MM-dd"
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("## [$ReleaseVersion] - $date")
    $lines.Add("")

    foreach ($name in $order) {
        if ($groups[$name].Count -eq 0) {
            continue
        }
        $lines.Add("### $name")
        foreach ($subject in $groups[$name]) {
            $lines.Add("- $subject")
        }
        $lines.Add("")
    }

    return ($lines -join "`n").TrimEnd() + "`n"
}

function Update-ChangelogFile {
    param([string]$Section)

    $path = Join-Path $root "CHANGELOG.md"
    $header = "# Changelog"
    if (-not (Test-Path -LiteralPath $path)) {
        $content = "$header`n`n$Section"
        Set-Content -LiteralPath $path -Value $content -Encoding utf8NoBOM -NoNewline
        return
    }

    $existing = Get-Content -Raw -LiteralPath $path
    if ($null -eq $existing) {
        $existing = ""
    }
    $existing = $existing -replace "`r`n", "`n"

    if ($existing -match '(?s)^# Changelog\s*\n') {
        $rest = $existing.Substring($Matches[0].Length).TrimStart("`n")
        if ([string]::IsNullOrWhiteSpace($rest)) {
            $content = "$header`n`n$Section"
        }
        else {
            $content = "$header`n`n$Section`n$rest"
            if (-not $content.EndsWith("`n")) {
                $content += "`n"
            }
        }
    }
    else {
        $trimmed = $existing.TrimStart()
        $content = "$header`n`n$Section"
        if (-not [string]::IsNullOrWhiteSpace($trimmed)) {
            $content += "`n$trimmed"
            if (-not $content.EndsWith("`n")) {
                $content += "`n"
            }
        }
    }

    Set-Content -LiteralPath $path -Value $content -Encoding utf8NoBOM -NoNewline
}

function Assert-ReleaseReady {
    param([string]$Tag)

    $status = Invoke-Git -GitArgs @("status", "--porcelain")
    if (-not [string]::IsNullOrWhiteSpace($status.Text)) {
        Write-Error "Working tree is dirty. Commit or stash changes before releasing."
    }

    $branch = (Invoke-Git -GitArgs @("rev-parse", "--abbrev-ref", "HEAD")).Text
    if ($branch -ne "main") {
        Write-Error "Releases must be cut from main (current branch: $branch)."
    }

    $null = Invoke-Git -GitArgs @("fetch", "origin")

    $originMain = Invoke-Git -GitArgs @("rev-parse", "--verify", "origin/main") -AllowFail
    if ($originMain.ExitCode -ne 0) {
        Write-Error "origin/main was not found after git fetch origin."
    }

    $behind = [int](Invoke-Git -GitArgs @("rev-list", "--count", "HEAD..origin/main")).Text
    if ($behind -gt 0) {
        Write-Error "HEAD is $behind commit(s) behind origin/main. Pull before releasing."
    }

    if (Test-TagExists -Tag $Tag) {
        Write-Error "Tag $Tag already exists locally or on origin."
    }

    $userName = (Invoke-Git -GitArgs @("config", "--get", "user.name") -AllowFail).Text
    $userEmail = (Invoke-Git -GitArgs @("config", "--get", "user.email") -AllowFail).Text
    if ([string]::IsNullOrWhiteSpace($userName) -or [string]::IsNullOrWhiteSpace($userEmail)) {
        Write-Error "Git user.name and user.email must be configured to commit and tag."
    }
}

$current = Get-WorkspaceVersion
if ($PSBoundParameters.ContainsKey("Version")) {
    $next = ConvertTo-ReleaseVersion -Value $Version
}
else {
    $next = Get-NextVersion -Current $current -BumpKind $Bump
}

if ($next -eq $current) {
    Write-Error "Next version $next is the same as the current workspace version."
}

$tag = "v$next"
Assert-ReleaseReady -Tag $tag

$lastTag = Get-LatestReleaseTag
$subjects = @(Get-UnreleasedSubjects -LastTag $lastTag)
if ($subjects.Count -eq 0) {
    $since = if ($lastTag) { $lastTag } else { "the start of history" }
    Write-Error "No commits found after $since. Nothing to release."
}

$section = New-ChangelogSection -ReleaseVersion $next -Subjects $subjects
$commitMessage = "chore(release): $tag"

Write-Host "Current version: $current"
Write-Host "Next version:    $next"
Write-Host "Tag:             $tag"
if ($lastTag) {
    Write-Host "Commits since:   $lastTag"
}
else {
    Write-Host "Commits since:   (no previous v* tag)"
}
Write-Host ""
Write-Host $section
Write-Host "Commit: $commitMessage"
Write-Host "Tag:    git tag -a $tag -m `"Rune Browser $tag`""
Write-Host "Push:   git push origin HEAD"
Write-Host "        git push origin $tag"

if ($DryRun) {
    Write-Host ""
    Write-Host "Dry run only; no files written."
    exit 0
}

if (-not $Yes) {
    $answer = Read-Host "Release $tag? [y/N]"
    if ($answer -notin @("y", "Y", "yes", "YES")) {
        Write-Host "Release cancelled."
        exit 1
    }
}

$bumpScript = Join-Path $PSScriptRoot "bump-version.ps1"
& $bumpScript -Version $next
if (-not $?) {
    Write-Error "bump-version.ps1 failed."
}

& cargo update --workspace
if ($LASTEXITCODE -ne 0) {
    Write-Error "cargo update --workspace failed with exit code $LASTEXITCODE. Version files were changed; inspect the working tree before retrying."
}

Update-ChangelogFile -Section $section

$stage = @(
    "Cargo.toml",
    "Cargo.lock",
    "CHANGELOG.md",
    "crates/app/Cargo.toml",
    "crates/desktop/Cargo.toml",
    "crates/engine/Cargo.toml",
    "crates/adblock/Cargo.toml"
)
$null = Invoke-Git -GitArgs (@("add", "--") + $stage)

$commit = Invoke-Git -GitArgs @("commit", "-m", $commitMessage) -AllowFail
if ($commit.ExitCode -ne 0) {
    Write-Error "git commit failed: $($commit.Text)"
}

$tagged = Invoke-Git -GitArgs @("tag", "-a", $tag, "-m", "Rune Browser $tag") -AllowFail
if ($tagged.ExitCode -ne 0) {
    Write-Error "git tag failed: $($tagged.Text). The release commit exists locally; create the tag before pushing."
}

$pushHead = Invoke-Git -GitArgs @("push", "origin", "HEAD") -AllowFail
if ($pushHead.ExitCode -ne 0) {
    Write-Host "Commit and tag succeeded locally, but pushing the branch failed."
    Write-Host "Retry with:"
    Write-Host "  git push origin HEAD"
    Write-Host "  git push origin $tag"
    Write-Error "git push origin HEAD failed: $($pushHead.Text)"
}

$pushTag = Invoke-Git -GitArgs @("push", "origin", $tag) -AllowFail
if ($pushTag.ExitCode -ne 0) {
    Write-Host "The release commit was pushed, but pushing $tag failed."
    Write-Host "Retry with:"
    Write-Host "  git push origin $tag"
    Write-Error "git push origin $tag failed: $($pushTag.Text)"
}

Write-Host ""
Write-Host "Released $tag. GitHub Actions will build and publish the Windows binary."
