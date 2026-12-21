<#
.SYNOPSIS
    Builds MinDrop Pure Rust Native Iced 0.14 release binary (`MinDrop.exe`) and
    Split-Hero `MinSetup` Single-File LZMA2/BLAKE3/SHA-256 SFX Installer.

    Always builds `web-portal` FIRST so `rust-embed` in `mindrop-core` embeds the
    latest MinDesign v2 Warp Sky-Teal mobile portal bundle!
#>
param(
    [switch]$SkipPortalBuild,
    [switch]$SkipTests,
    [switch]$SkipInstaller,
    [switch]$Locked,
    [string]$Repo = "pqminh-4/MinDrop",
    [string]$CertPfxPath = "",
    [string]$CertPassword = ""
)

$ErrorActionPreference = "Stop"
$Root = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $Root

function Invoke-SmokeTest {
    param(
        [Parameter(Mandatory = $true)][string]$ExePath,
        [Parameter(Mandatory = $true)][string]$Label
    )
    $proc = Start-Process -FilePath $ExePath -ArgumentList "--smoke-test" -Wait -PassThru -NoNewWindow
    if ($proc.ExitCode -ne 0) {
        throw "$Label --smoke-test failed with exit code $($proc.ExitCode)"
    }
}

# 1. Read canonical workspace version from root Cargo.toml
$CargoRaw = [System.IO.File]::ReadAllText((Join-Path $Root "Cargo.toml"))
$VerMatch = [regex]::Match($CargoRaw, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $VerMatch.Success) {
    throw "Unable to parse workspace version from Cargo.toml"
}
$Version = $VerMatch.Groups[1].Value
Write-Host "==> Building MinDrop v$Version (Pure Rust Iced 0.14 + MinSetup Split-Hero)" -ForegroundColor Cyan

# 2. Build web-portal FIRST so rust-embed embeds the latest CSS v2 portal assets
if (-not $SkipPortalBuild) {
    Write-Host "==> [1/6] Typechecking & building web-portal (React 19 + Tailwind v4 MinDesign v2)..." -ForegroundColor Cyan
    $PortalDir = Join-Path $Root "web-portal"
    if (-not (Test-Path (Join-Path $PortalDir "node_modules"))) {
        pnpm --dir $PortalDir install --frozen-lockfile
        if ($LASTEXITCODE -ne 0) { throw "pnpm install for web-portal failed" }
    }
    pnpm --dir $PortalDir exec tsc --noEmit
    if ($LASTEXITCODE -ne 0) { throw "web-portal TypeScript typecheck failed" }
    pnpm --dir $PortalDir build
    if ($LASTEXITCODE -ne 0) { throw "web-portal build failed" }
} else {
    Write-Host "==> [1/6] Skipping web-portal build (-SkipPortalBuild set)" -ForegroundColor Yellow
}

$PortalIndex = Join-Path $Root "web-portal\dist\index.html"
if (-not (Test-Path $PortalIndex)) {
    throw "Missing web-portal/dist/index.html — rust-embed requires built web-portal assets"
}

$LockArgs = @()
if ($Locked) {
    $LockArgs = @("--locked")
}

# 3. Run full Rust workspace clippy & tests
if (-not $SkipTests) {
    Write-Host "==> [2/6] Running cargo clippy (-D warnings) & cargo test --workspace..." -ForegroundColor Cyan
    cargo clippy --workspace --all-targets @LockArgs -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "cargo clippy --workspace failed" }
    cargo test --workspace @LockArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo test --workspace failed" }
} else {
    Write-Host "==> [2/6] Skipping clippy & tests (-SkipTests set)" -ForegroundColor Yellow
}

# 4. Build release binaries (MinDrop.exe + MinSetup stub + SFX packager)
Write-Host "==> [3/6] Building release binaries (mindrop-iced + mindrop-setup)..." -ForegroundColor Cyan
cargo build --release @LockArgs -p mindrop-iced -p mindrop-setup
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$TargetRel = Join-Path $Root "target\release"
$AppExe = Join-Path $TargetRel "MinDrop.exe"
$StubExe = Join-Path $TargetRel "mindrop-setup-stub.exe"
$PackagerExe = Join-Path $TargetRel "mindrop-packager.exe"

foreach ($bin in @($AppExe, $StubExe, $PackagerExe)) {
    if (-not (Test-Path $bin)) {
        throw "Expected release binary missing: $bin"
    }
}

# 5. Run headless smoke tests on compiled release binaries
Write-Host "==> [4/6] Verifying release binaries (--smoke-test)..." -ForegroundColor Cyan
Invoke-SmokeTest -ExePath $AppExe -Label "MinDrop.exe"
Invoke-SmokeTest -ExePath $StubExe -Label "mindrop-setup-stub.exe"

# 6. Stage standalone Pure Rust portable folder (zero .NET / Avalonia DLLs)
Write-Host "==> [5/6] Staging standalone Pure Rust payload in dist-native/win-x64..." -ForegroundColor Cyan
$DistRoot = Join-Path $Root "dist-native"
$StageDir = Join-Path $DistRoot "win-x64"
if (Test-Path $StageDir) {
    Remove-Item -Recurse -Force $StageDir
}
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
Copy-Item $AppExe (Join-Path $StageDir "MinDrop.exe") -Force

$AppSizeMb = [math]::Round((Get-Item (Join-Path $StageDir "MinDrop.exe")).Length / 1MB, 2)
Write-Host "    Staged single-file MinDrop.exe ($AppSizeMb MB)" -ForegroundColor Green

# 7. Pack Split-Hero MinSetup single-file SFX installer
if (-not $SkipInstaller) {
    Write-Host "==> [6/6] Packing Split-Hero MinSetup SFX Installer (LZMA2 + BLAKE3 + SHA-256)..." -ForegroundColor Cyan
    $SetupFileName = "MinDrop_${Version}_x64-setup.exe"
    $SetupExe = Join-Path $DistRoot $SetupFileName

    & $PackagerExe --stub $StubExe --out $SetupExe --file (Join-Path $StageDir "MinDrop.exe")
    if ($LASTEXITCODE -ne 0) { throw "mindrop-packager failed" }
    if (-not (Test-Path $SetupExe)) { throw "Missing packaged setup: $SetupExe" }

    if (-not [string]::IsNullOrWhiteSpace($CertPfxPath) -and (Test-Path $CertPfxPath)) {
        $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
        if ($signtool) {
            & $signtool.Source sign /fd SHA256 /f $CertPfxPath /p $CertPassword /tr http://timestamp.digicert.com /td SHA256 $SetupExe
            if ($LASTEXITCODE -ne 0) { throw "signtool failed" }
        } else {
            Write-Warning "signtool.exe not found — skipped Authenticode signing."
        }
    }

    # Verify the packed SFX installer stub boots cleanly in headless smoke-test mode
    Invoke-SmokeTest -ExePath $SetupExe -Label $SetupFileName

    $SetupHash = (Get-FileHash -Path $SetupExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $AppHash = (Get-FileHash -Path (Join-Path $StageDir "MinDrop.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
    $SetupSizeBytes = [int64](Get-Item $SetupExe).Length
    $SetupSizeMb = [math]::Round($SetupSizeBytes / 1MB, 2)

    $Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    $ShaSumsPath = Join-Path $DistRoot "SHA256SUMS.txt"
    $ShaContent = "$SetupHash  $SetupFileName`n$AppHash  win-x64/MinDrop.exe`n"
    [System.IO.File]::WriteAllText($ShaSumsPath, $ShaContent, $Utf8NoBom)

    $NotesVi = "- Giao diện MinDesign v3.2 Tactile Aurora Glass (Option 4) không viền với kính mờ xuyên thấu Windows 11 thật (DX12 DirectComposition + WS_EX_NOREDIRECTIONBITMAP) và lớp bảo vệ WM_STYLECHANGING chống bóng nút _ [] x khi phóng to/khôi phục.`n- Đưa toàn bộ 5 chế độ hiển thị, Độ mờ nền & Độ đục Dock vào Cài đặt; giữ trọn bộ lõi truyền P2P QUIC 50GB+ Pause/Resume 2 chiều, Khay Kính nổi bám mép, Cổng QR Web 2 chiều (RFC 5987, upload nối tiếp 4 MiB), Quick Tunnel 4G/5G ghim SHA-256 và Tự động Cập nhật trong ứng dụng."
    $NotesEn = "- MinDesign v3.2 Tactile Aurora Glass (Option 4) borderless UI with true Windows 11 see-through frosted glass (DX12 DirectComposition + WS_EX_NOREDIRECTIONBITMAP) and Win32 WM_STYLECHANGING frameless maximize guard.`n- Moved all 5 glass modes, Backdrop Frost, and Dock Opacity into Settings; preserves 50GB+ P2P QUIC transfers with 2-way Pause/Resume, Floating Edge Glass Shelf, live-syncing 2-way QR Web Portal (RFC 5987, 4 MiB resumable upload), SHA-256 pinned 4G/5G Quick Tunnel, and in-app SHA-256 Auto-Updater."

    $Manifest = [ordered]@{
        version             = $Version
        publishedAt         = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
        minSupportedVersion = "2.0.0"
        notesVi             = $NotesVi
        notesEn             = $NotesEn
        releasePageUrl      = "https://github.com/$Repo/releases/tag/v$Version"
        windowsX64          = [ordered]@{
            url       = "https://github.com/$Repo/releases/download/v$Version/$SetupFileName"
            sha256    = $SetupHash
            sizeBytes = $SetupSizeBytes
            fileName  = $SetupFileName
        }
    }
    $ManifestPath = Join-Path $DistRoot "latest.json"
    [System.IO.File]::WriteAllText($ManifestPath, ($Manifest | ConvertTo-Json -Depth 4), $Utf8NoBom)

    $ReleaseNotesPath = Join-Path $DistRoot "RELEASE_NOTES.md"
    $ReleaseNotes = @"
## MinDrop v$Version — VisionOS Tactile Aurora Glass (Pure Rust Iced 0.14)

### Điểm nổi bật (Tiếng Việt)
$NotesVi

### Highlights (English)
$NotesEn

---

### Tệp đính kèm / Release Assets (Windows 10/11 x64)
- **``$SetupFileName``** *(Khuyên dùng / Recommended — $SetupSizeMb MB)*: Bộ cài đặt 1 tệp thuần Rust **MinSetup** (LZMA2 + BLAKE3 + SHA-256), hỗ trợ cài 0-UAC cho người dùng hiện tại hoặc toàn máy, kèm trình gỡ cài đặt sạch.
- **``MinDrop.exe``** *($AppSizeMb MB)*: Bản Portable đơn tệp thuần Rust (chạy ngay, không cần cài đặt).
- **``SHA256SUMS.txt``**: Bảng mã kiểm tra toàn vẹn SHA-256.
- **``latest.json``**: Manifest cho hệ thống Tự động Cập nhật trong ứng dụng.

### SHA-256 Checksums
``````text
$SetupHash  $SetupFileName
$AppHash  win-x64/MinDrop.exe
``````
"@
    [System.IO.File]::WriteAllText($ReleaseNotesPath, $ReleaseNotes, $Utf8NoBom)

    Write-Host ""
    Write-Host "MINDROP PURE RUST RELEASE COMPLETE!" -ForegroundColor Green
    Write-Host "  Portable EXE : $StageDir\MinDrop.exe ($AppSizeMb MB)" -ForegroundColor Green
    Write-Host "  MinSetup SFX : $SetupExe ($SetupSizeMb MB)" -ForegroundColor Green
    Write-Host "  SHA-256      : $SetupHash" -ForegroundColor DarkCyan
    Write-Host "  Checksums    : $ShaSumsPath" -ForegroundColor DarkCyan
    Write-Host "  Manifest     : $ManifestPath" -ForegroundColor DarkCyan
    Write-Host "  ReleaseNotes : $ReleaseNotesPath" -ForegroundColor DarkCyan
}
