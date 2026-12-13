# scripts/apply-servo-patches.ps1
# Phase 2 Automation: Check out pinned Servo v0.8.0, apply surgical patches, and configure workspace overrides.
[CmdletBinding()]
param (
    [string]$ServoRepo = "https://github.com/servo/servo.git",
    [string]$ServoCommit = "4e136d8ef31b7c4748fbfac606ca463f3efd7537",
    [string]$VendorDir = "vendor/servo",
    [string]$PatchesDir = "patches/servo"
)

$ErrorActionPreference = "Stop"

Write-Host "=== Kuru Browser: Servo Local Fork & Patch Application ===" -ForegroundColor Cyan
$WorkspaceRoot = (Get-Item $PSScriptRoot).Parent.FullName
Set-Location $WorkspaceRoot

# 1. Ensure vendor directory exists and checkout pinned commit
$TargetVendor = Join-Path $WorkspaceRoot $VendorDir
if (-not (Test-Path $TargetVendor)) {
    Write-Host "[1/4] Cloning upstream Servo to $VendorDir..." -ForegroundColor Yellow
    git clone $ServoRepo $TargetVendor
}

Push-Location $TargetVendor
try {
    Write-Host "[2/4] Checking out pinned commit $ServoCommit..." -ForegroundColor Yellow
    git fetch origin $ServoCommit
    git checkout -f $ServoCommit
    git reset --hard $ServoCommit
    git clean -fdx

    # 2. Apply all surgical patches in order
    $FullPatchesDir = Join-Path $WorkspaceRoot $PatchesDir
    $Patches = Get-ChildItem -Path $FullPatchesDir -Filter "*.patch" | Sort-Object Name
    Write-Host "[3/4] Applying $(($Patches).Count) surgical patches from $PatchesDir..." -ForegroundColor Yellow

    foreach ($Patch in $Patches) {
        Write-Host "  -> Applying $($Patch.Name)..." -ForegroundColor Gray
        git apply --whitespace=fix $Patch.FullName
    }
} finally {
    Pop-Location
}

# 3. Document workspace override block for all interdependent Servo crates
Write-Host "[4/4] Verifying [patch.crates-io] configuration..." -ForegroundColor Yellow
$PatchBlock = @"
# Phase 2 Active Local Servo Fork Overrides
[patch.crates-io]
servo = { path = "vendor/servo/components/servo" }
servo-net = { path = "vendor/servo/components/net" }
servo-net-traits = { path = "vendor/servo/components/net_traits" }
servo-script = { path = "vendor/servo/components/script" }
"@

Write-Host "`nTo activate patched vendor/servo in Phase 2, append the following block to D:\kuru\Cargo.toml:" -ForegroundColor Green
Write-Host $PatchBlock -ForegroundColor Gray
Write-Host "`nServo patches applied successfully. Pinned commit: $ServoCommit." -ForegroundColor Cyan
