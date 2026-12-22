$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ([Environment]::OSVersion.Version.Build -lt 17763) { exit 10 }
$exe = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\winget.exe'
if (Test-Path -LiteralPath $exe) { exit 0 }
try {
    Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe
    if (Test-Path -LiteralPath $exe) { exit 0 }
} catch {
    # App Installer may be absent or too old to supply the winget alias.
}

# Pin release artifacts together. Never import a downloaded PowerShell module.
$source = 'https://github.com/microsoft/winget-cli/releases/download/v1.30.320'
$work = Join-Path ([IO.Path]::GetTempPath()) ('NewPC-WinGet-' + [Guid]::NewGuid().ToString('N'))
$client = New-Object Net.WebClient
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
function Get-ReleaseAsset([string]$Name, [string]$Hash) {
    $file = Join-Path $work $Name
    $client.DownloadFile("$source/$Name", $file)
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $Hash) { exit 14 }
    return $file
}

$code = 11
try {
    New-Item -ItemType Directory -Path $work | Out-Null
    $bundle = Get-ReleaseAsset 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe.msixbundle' 'b2e5161a4e767b18965712a709ddb1b9c01e277a315deb0e125637fa2e627a3c'
    $needed = @{
        'Microsoft.VCLibs.140.00' = '14.0.33519.0'
        'Microsoft.VCLibs.140.00.UWPDesktop' = '14.0.33728.0'
        'Microsoft.WindowsAppRuntime.1.8' = '8000.616.304.0'
    }
    $missing = foreach ($id in $needed.Keys) {
        $version = $needed[$id]
        if (!(Get-AppxPackage -Name $id | Where-Object { $_.Architecture -eq 'X64' -and [version]$_.Version -ge [version]$version })) {
            $id + '_' + $version + '_x64.appx'
        }
    }
    $options = @{Path=$bundle}
    if ($missing) {
        $zip = Get-ReleaseAsset 'DesktopAppInstaller_Dependencies.zip' '30201a7a84d2204ec2f22729794f86f726cde5c6f33437d1e54a2bc113b500a0'
        $code = 15
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive = [IO.Compression.ZipFile]::OpenRead($zip)
        try {
            $options.DependencyPath = @(foreach ($name in $missing) {
                $path = Join-Path $work $name
                [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry("x64/$name"), $path)
                $path
            })
        } finally { $archive.Dispose() }
    }
    $code = 12
    Add-AppxPackage @options
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit $code
} finally {
    $client.Dispose()
    if (Test-Path -LiteralPath $work) {
        Get-ChildItem -LiteralPath $work -File | Remove-Item -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $work -ErrorAction SilentlyContinue
    }
}
for ($i=0; $i -lt 20; $i++) {
    if (Test-Path -LiteralPath $exe) { exit 0 }
    Start-Sleep -Milliseconds 500
}
exit 13
