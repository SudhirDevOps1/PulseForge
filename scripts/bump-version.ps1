<#
.SYNOPSIS
    Bumps the PulseForge version across every manifest that carries it.

.DESCRIPTION
    Keeps these files in sync (they must never drift):
      - Cargo.toml                     [workspace.package] version
      - src-tauri/tauri.conf.json       "version"
      - ui/package.json                "version"
      - ui/src/config/version.ts       APP_VERSION + APP_RELEASE_DATE

    Cargo.lock is refreshed by the next cargo command.

.PARAMETER Version
    New semantic version, e.g. 0.7.0.

.PARAMETER WhatIf
    Show what would change without writing anything.

.EXAMPLE
    .\scripts\bump-version.ps1 -Version 0.7.0

.EXAMPLE
    .\scripts\bump-version.ps1 -Version 0.7.0 -WhatIf
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$releaseDate = Get-Date -Format 'yyyy-MM-dd'
$changed = 0

function Update-FileContent {
    param(
        [string]$RelativePath,
        [scriptblock]$Transform
    )

    $fullPath = Join-Path $root $RelativePath
    if (-not (Test-Path $fullPath)) {
        throw "Expected file not found: $RelativePath"
    }

    $before = [System.IO.File]::ReadAllText($fullPath)
    $after = & $Transform $before
    if ($after -eq $before) {
        throw "No version pattern matched in $RelativePath - refusing to silently skip it."
    }

    if ($PSCmdlet.ShouldProcess($RelativePath, "set version to $Version")) {
        [System.IO.File]::WriteAllText($fullPath, $after)
    }
    $script:changed++
    Write-Host "  $RelativePath"
}

# 1. Cargo workspace version
Update-FileContent 'Cargo.toml' {
    param($content)
    $lines = $content -split "(?<=\n)"
    $inWorkspacePackage = $false
    $found = $false
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $trimmed = $lines[$i].Trim()
        if ($trimmed -eq '[workspace.package]') { $inWorkspacePackage = $true; continue }
        if ($inWorkspacePackage -and $trimmed.StartsWith('[')) { $inWorkspacePackage = $false }
        if ($inWorkspacePackage -and $lines[$i] -match '^version = "[^"]+"') {
            $lines[$i] = $lines[$i] -replace '^version = "[^"]+"', "version = `"$Version`""
            $found = $true
        }
    }
    if (-not $found) { throw 'workspace.package version not found' }
    -join $lines
}

# 2. Tauri config
Update-FileContent 'src-tauri/tauri.conf.json' {
    param($content)
    [regex]::Replace($content, '("version"\s*:\s*")[^"]+(")', "`${1}$Version`${2}", 1)
}

# 3. UI package manifest
Update-FileContent 'ui/package.json' {
    param($content)
    [regex]::Replace($content, '("version"\s*:\s*")[^"]+(")', "`${1}$Version`${2}", 1)
}

# 4. Central UI version config (version + release date)
Update-FileContent 'ui/src/config/version.ts' {
    param($content)
    $next = [regex]::Replace($content, 'export const APP_VERSION = "[^"]+";', "export const APP_VERSION = `"$Version`";")
    [regex]::Replace($next, 'export const APP_RELEASE_DATE = "[^"]+";', "export const APP_RELEASE_DATE = `"$releaseDate`";")
}

Write-Host ''
Write-Host "PulseForge version set to $Version ($changed files)."
Write-Host 'Next: update CHANGELOG.md, run the quality gates, commit, then tag the release.'
