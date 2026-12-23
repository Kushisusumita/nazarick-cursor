# Overlord - Ainz Regalia: downloads the latest release and installs it for the current user.
# irm https://raw.githubusercontent.com/Kushisusumita/nazarick-cursor/main/install.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $temp = Join-Path $env:TEMP "nazarick-cursor-$([guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory $temp | Out-Null
    try {
        Write-Host 'Downloading the cursors...'
        Invoke-WebRequest -UseBasicParsing 'https://github.com/Kushisusumita/nazarick-cursor/releases/latest/download/nazarick-cursor-windows.zip' -OutFile "$temp\theme.zip"
        Expand-Archive "$temp\theme.zip" "$temp\theme"
        Write-Host 'Installing...'
        $setup = Start-Process "$temp\theme\NazarickFX.exe" -ArgumentList 'install', '--quiet' -PassThru
        $null = $setup.Handle # Keeps the exit code readable.
        $setup.WaitForExit()
        if ($setup.ExitCode -ne 0) { throw 'Installation failed.' }
        Write-Host 'Done! Right-click the ruby in the tray for settings.' -ForegroundColor Green
    }
    finally { Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue }
}
