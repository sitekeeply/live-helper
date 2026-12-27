$ErrorActionPreference = 'Stop'
$packages = @(Get-ChildItem -LiteralPath dist -File -Filter "live-helper-*-windows-x64.msi")
if ($packages.Count -ne 1) { throw "Expected one MSI" }
$package = $packages[0].FullName
$setup = [System.IO.Path]::ChangeExtension($package, '.exe')
$exe = Join-Path $env:ProgramFiles 'TTS Workbench\tts-workbench.exe'
$state = Join-Path $env:ProgramData 'TTSWorkbench'
if ((Test-Path $exe) -or (Test-Path $state)) { throw 'Expected a clean test runner' }

function Invoke-WorkbenchMsi([string]$Verb, [string]$Installer) {
    $log = Join-Path $env:RUNNER_TEMP ((Split-Path $Installer -Leaf) + $Verb.Substring(1) + ".log")
    $process = Start-Process msiexec.exe -ArgumentList @(
        $Verb, ('"' + $Installer + '"'), '/qn', '/norestart', '/L*v', ('"' + $log + '"')
    ) -PassThru -WindowStyle Hidden
    if (!$process.WaitForExit(90000)) {
        Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        if (Test-Path $log) { Get-Content -LiteralPath $log -Tail 40 }
        throw "MSI $Verb timed out"
    }
    if ($process.ExitCode -notin 0,3010) {
        Select-String -LiteralPath $log -Pattern 'Return value 3|Error \d+' -Context 10,1
        throw "MSI $Verb failed with exit code $($process.ExitCode)"
    }
}

# Generate two product IDs with the same version and upgrade code, as on a re-release.
$upgradeDir = Join-Path $env:RUNNER_TEMP 'upgrade'
$upgrade = Join-Path $upgradeDir (Split-Path -Leaf $package)
$installed = $package
$proc = Start-Process -FilePath $setup -ArgumentList '--quiet' -PassThru -Wait
if ($proc.ExitCode -ne 0) { throw "EXE installation failed with exit code $($proc.ExitCode)" }
try {
    $bin = Split-Path -Parent $exe
    if (!(Test-Path (Join-Path $bin 'live-helper-runtime.exe'))) { throw 'Missing packaged runtime' }
    if (Get-ChildItem -LiteralPath $bin -File | Where-Object { $_.Name -match '^(uv|python.*)\.exe$|\.py$' }) {
        throw 'The package contains a separate Python launcher, uv or Python script'
    }
    python packaging/check_console.py
    if ($LASTEXITCODE -ne 0) { throw 'Fresh installation failed' }
    python packaging/build_native.py --target windows-x64 --version $env:TTS_WB_RELEASE_VERSION --msi-only --dist-dir $upgradeDir
    if ($LASTEXITCODE -ne 0) { throw 'MSI rebuild failed' }
    $sentinel = Join-Path $state 'data\preserve.txt'
    Set-Content -LiteralPath $sentinel -Value 'test'
    Invoke-WorkbenchMsi '/i' $upgrade
    $installed = $upgrade
    if ((Get-Content -LiteralPath $sentinel) -ne 'test') { throw 'Upgrade removed user data' }
    if (!(Test-Path $exe)) { throw 'Missing server' }
    $svc = Get-CimInstance Win32_Service -Filter "Name='TTSWorkbench'"
    if ($svc.State -ne 'Running' -or $svc.StartMode -ne 'Auto') { throw 'Service did not start automatically' }
    if ($svc.StartName -ne 'NT AUTHORITY\LocalService') { throw 'Unexpected service account' }
    python packaging/check_console.py
    if ($LASTEXITCODE -ne 0) { throw 'Installed console is unavailable' }
    Restart-Service TTSWorkbench
    $restarted = Get-CimInstance Win32_Service -Filter "Name='TTSWorkbench'"
    if ($restarted.State -ne 'Running' -or $restarted.ProcessId -eq $svc.ProcessId) {
        throw 'The service did not restart'
    }
    python packaging/check_console.py
    if ($LASTEXITCODE -ne 0) { throw 'Console did not recover after a restart' }
} catch {
    Get-Service TTSWorkbench -ErrorAction SilentlyContinue | Format-List Status,Name,StartType
    foreach ($name in @('service-error.log', 'runtime\install.log')) {
        $file = Join-Path $state $name
        if (Test-Path $file) { Get-Content -LiteralPath $file -Tail 20 }
    }
    throw
} finally {
    Invoke-WorkbenchMsi '/x' $installed
}
if (Get-Service TTSWorkbench -ErrorAction SilentlyContinue) { throw 'Service remains after uninstall' }
if (Test-Path $exe) { throw 'Server remains after uninstall' }
if (!(Test-Path (Join-Path $state 'data\preserve.txt'))) { throw 'Uninstall removed user data' }
