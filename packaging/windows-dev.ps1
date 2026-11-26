# Runs cargo (or the Windows packaging script) inside the MSVC developer environment, for a local Windows build.
#
#   .\packaging\windows-dev.ps1 build --release -p ks-win     any cargo command
#   .\packaging\windows-dev.ps1 package                        packaging\build-rust.ps1: dist\KeySwitch, then the installer
#
# The target architecture is x64, or $env:KS_ARCHITECTURE (x64, x86, arm64). The script takes no named parameters on
# purpose: PowerShell would match a cargo flag such as -p against a prefix of one.
#
# cargo finds link.exe by itself only when nothing on PATH shadows it (Git for Windows ships its own link.exe), and some
# Visual Studio installs leave the Universal CRT out of vcvars' LIB (LNK1104: cannot open file 'ucrt.lib') although the
# Windows SDK has it. This script loads vcvars of the newest Visual Studio with the C++ tools and adds the UCRT of the
# newest Windows SDK when LIB lacks it. Without Inno Setup, -Package still leaves a working dist\KeySwitch before it fails.
$ErrorActionPreference = "Stop"
$CargoArguments = $args
$Package = $args.Count -eq 1 -and $args[0] -eq "package"
$Architecture = if ($env:KS_ARCHITECTURE) { $env:KS_ARCHITECTURE } else { "x64" }
if ($Architecture -notin "x64", "x86", "arm64") {
    throw "KS_ARCHITECTURE must be x64, x86 or arm64, not $Architecture"
}
$ProjectDirectory = Split-Path -Parent $PSScriptRoot

$Vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path -LiteralPath $Vswhere)) {
    throw "vswhere.exe is missing: install Visual Studio or Build Tools with the C++ workload"
}
$VisualStudio = & $Vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $VisualStudio) {
    throw "No Visual Studio with the C++ tools (Microsoft.VisualStudio.Component.VC.Tools.x86.x64)"
}
$Vcvars = Join-Path $VisualStudio "VC\Auxiliary\Build\vcvarsall.bat"
$HostArchitecture = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
$VcvarsArchitecture = if ($HostArchitecture -eq $Architecture) { $Architecture } else { "${HostArchitecture}_$Architecture" }

# The environment vcvars leaves, imported into this process.
$Environment = & cmd.exe /d /c "`"$Vcvars`" $VcvarsArchitecture >nul && set"
if ($LASTEXITCODE -ne 0) {
    throw "vcvarsall.bat $VcvarsArchitecture failed"
}
foreach ($Line in $Environment) {
    $Equals = $Line.IndexOf("=")
    if ($Equals -gt 0) {
        [Environment]::SetEnvironmentVariable($Line.Substring(0, $Equals), $Line.Substring($Equals + 1), "Process")
    }
}

if ($env:LIB -notmatch "\\ucrt\\") {
    $Kits = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10"
    $Sdk = Get-ChildItem -LiteralPath (Join-Path $Kits "Lib") -Directory -ErrorAction SilentlyContinue |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName "ucrt\$Architecture\ucrt.lib") } |
        Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
    if (-not $Sdk) {
        throw "No Windows SDK under $Kits has ucrt\$Architecture\ucrt.lib: install the Windows SDK"
    }
    $env:LIB = "$env:LIB;$(Join-Path $Sdk.FullName "ucrt\$Architecture")"
    $Include = Join-Path $Kits "Include\$($Sdk.Name)\ucrt"
    if (Test-Path -LiteralPath $Include) {
        $env:INCLUDE = "$env:INCLUDE;$Include"
    }
    Write-Host "Added the Universal CRT of Windows SDK $($Sdk.Name) to LIB"
}

Push-Location $ProjectDirectory
try {
    if ($Package) {
        & (Join-Path $PSScriptRoot "build-rust.ps1") -Architecture $Architecture
    } else {
        & cargo @CargoArguments
        exit $LASTEXITCODE
    }
} finally {
    Pop-Location
}
