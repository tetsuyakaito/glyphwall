# SPDX-License-Identifier: GPL-3.0-or-later
# Run with the x64 GNU Rust toolchain and the UCRT64 SDK on PATH.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$build = Join-Path $root 'build-integration'
$scratch = Join-Path $build ("test-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $scratch -Force | Out-Null
function Invoke-GlyphfallCargo {
    param([string]$Action, [string]$Module, [string[]]$Options = @())
    $manifest = Join-Path $PSScriptRoot "modules/$Module/Cargo.toml"
    & cargo $Action --locked --manifest-path $manifest @Options
    if ($LASTEXITCODE -ne 0) { throw "cargo $Action failed for $Module" }
}
$vars = @{
    CARGO_TARGET_DIR = $build
    GLYPHFALL_ROOT = $root
    GLYPHFALL_FIXTURES = Join-Path $root 'examples/media'
    GF_TEST_HOME = $scratch
    GLYPHFALL_TEST_HOME = $scratch
    TEMP = $scratch
    TMP = $scratch
}
$old = @{}
try {
    foreach ($key in $vars.Keys) {
        $old[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, $vars[$key])
    }
    Invoke-GlyphfallCargo build windows-cli @('--bin','glyphfall')
    Invoke-GlyphfallCargo check windows-wgl-probe
    foreach ($module in 'windows-cli','windows-daemon','windows-engine','windows-tray-host',
            'windows-tray-policy','media-clock','media-postprocess','atlas','motion',
            'control-wire','playlist','settings','cli') {
        Invoke-GlyphfallCargo test $module
    }
    Invoke-GlyphfallCargo test windows-host @('--lib')
    Invoke-GlyphfallCargo test windows-presentation @('--lib')
    Invoke-GlyphfallCargo test offscreen @('--test','atlas_bands')
    Invoke-GlyphfallCargo test media-native @('--test','windows_paths','--','--ignored')
    & python -B -m unittest discover -s "$PSScriptRoot/modules/windows-private-stage" -p test_verify_stage.py
    if ($LASTEXITCODE -ne 0) { throw 'Stage verifier tests failed' }
} finally {
    foreach ($key in $old.Keys) {
        [Environment]::SetEnvironmentVariable($key, $old[$key])
    }
}
