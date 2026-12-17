$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ([Environment]::OSVersion.Version.Build -lt 17763) { exit 10 }
$exe = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\winget.exe'
if (Test-Path -LiteralPath $exe) { exit 0 }
try {
    Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe
    if (Test-Path -LiteralPath $exe) { exit 0 }
} catch {
    # App Installer may be absent on a fresh Windows installation.
}
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    if (!(Get-Module -ListAvailable -Name Microsoft.WinGet.Client)) {
        Install-PackageProvider -Name NuGet -Scope CurrentUser -MinimumVersion 2.8.5.201 -Force | Out-Null
        $repo = Get-PSRepository -Name PSGallery
        if ($repo.SourceLocation.TrimEnd('/') -ne 'https://www.powershellgallery.com/api/v2') { exit 11 }
        Install-Module -Name Microsoft.WinGet.Client -Scope CurrentUser -Repository PSGallery -Force
    }
    Import-Module Microsoft.WinGet.Client
} catch { exit 11 }
try {
    Microsoft.WinGet.Client\Repair-WinGetPackageManager
} catch { exit 12 }
for ($i=0; $i -lt 20; $i++) {
    if (Test-Path -LiteralPath $exe) { exit 0 }
    Start-Sleep -Milliseconds 500
}
exit 13
