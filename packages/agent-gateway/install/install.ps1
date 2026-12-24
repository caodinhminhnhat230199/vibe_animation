# Installs the vbie agent gateway for this Windows user: a Node runtime if needed, the gateway, and a sign-in
# entry that keeps it running on 127.0.0.1. Needs no administrator. Run the exact command the editor shows:
#   $env:VBIE_EDITOR='<editor>'; irm <editor>/install.ps1 | iex
# Uninstall:
#   $env:VBIE_UNINSTALL='1'; irm <editor>/install.ps1 | iex
# Works in Windows PowerShell 5.1 and PowerShell 7. ASCII only: 5.1 reads a download without a charset as Latin-1.
& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue' # drawing the progress bar makes 5.1 downloads many times slower
  $nodeVersion = 'v24.11.0'
  $dir = "$env:USERPROFILE\.vbie"
  $port = if ($env:VBIE_AI_PORT) { $env:VBIE_AI_PORT } else { '8787' }
  $runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  $runName = 'vbie-agent-gateway'
  # Windows' own tar (10 1803 and later): a tar from Git would read C: as a host name.
  $tar = "$env:SystemRoot\System32\tar.exe"

  function Test-Gateway { try { [bool](Invoke-RestMethod "http://127.0.0.1:$port/health" -TimeoutSec 2).ok } catch { $false } }

  function Stop-Gateway {
    # start.ps1 first, or it would start the gateway again.
    foreach ($script in "$dir\start.ps1", "$dir\gateway\server.js") {
      Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe' OR Name = 'node.exe'" |
        Where-Object { "$($_.CommandLine)".IndexOf($script, [StringComparison]::OrdinalIgnoreCase) -ge 0 } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    }
    for ($try = 1; Test-Gateway; $try++) {
      # Not started from ~\.vbie, or started by an administrator, whose processes this window cannot see.
      if ($try -ge 10) { throw "vbie: another agent gateway is using port $port. Close it, or use a PowerShell opened as administrator, then try again." }
      Start-Sleep -Milliseconds 500
    }
  }

  # Files stay locked for a moment after their process ends, or while an antivirus reads new ones.
  function Invoke-Retry([scriptblock]$action) {
    for ($try = 1; $true; $try++) {
      try { & $action; return } catch {
        if ($try -ge 40) { throw }
        Start-Sleep -Milliseconds 250
      }
    }
  }
  function Remove-Folder($path) { Invoke-Retry { if (Test-Path $path) { Remove-Item $path -Recurse -Force } } }
  function Move-Folder($from, $to) { Remove-Folder $to; Invoke-Retry { Move-Item $from $to } }

  if ($env:VBIE_UNINSTALL -eq '1') {
    Remove-Item Env:VBIE_UNINSTALL # or installing again from this window would uninstall
    Stop-Gateway
    Remove-ItemProperty $runKey $runName -ErrorAction SilentlyContinue
    Remove-Folder $dir
    Write-Host 'vbie: the agent gateway is removed.'
    return
  }

  $editor = "$env:VBIE_EDITOR"
  if ($editor -notmatch '\Ahttps?://[A-Za-z0-9.-]+(:[0-9]+)?\z') {
    throw 'vbie: run the command shown in the editor (VBIE_EDITOR is missing or not an origin).'
  }
  # Plain http would let anyone on the network swap the gateway, or later act as the trusted editor.
  if ($editor -notmatch '\A(https://|http://(localhost|127\.0\.0\.1)(:|\z))') { throw 'vbie: the editor must be served over https.' }
  if ($port -notmatch '\A[0-9]{1,5}\z') { throw 'vbie: VBIE_AI_PORT must be a port number.' }
  if (-not (Test-Path $tar)) { throw 'vbie: this needs Windows 10 version 1803 or later.' }
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  New-Item -ItemType Directory -Force $dir | Out-Null

  # Unpacks with relative names: tar may not read a user folder with accents from its command line.
  function Expand-Download($url, $folder) {
    Remove-Folder $folder
    New-Item -ItemType Directory $folder | Out-Null
    Invoke-WebRequest -UseBasicParsing $url -OutFile "$folder\download"
    Push-Location $folder
    try { & $tar -xf download } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "vbie: could not unpack $url." }
    Remove-Item "$folder\download"
  }

  # Node 20 or later: the user's own, else the official build in ~\.vbie\node.
  $node = (Get-Command node.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
  if (-not $node -or [int]((& $node -p 'process.versions.node') -split '\.')[0] -lt 20) {
    $node = "$dir\node\node.exe"
    if (-not (Test-Path $node)) {
      $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
      $arch = @{ AMD64 = 'x64'; ARM64 = 'arm64' }[$arch]
      if (-not $arch) { throw 'vbie: this needs 64-bit Windows.' }
      Write-Host "vbie: downloading Node.js $nodeVersion..."
      Expand-Download "https://nodejs.org/dist/$nodeVersion/node-$nodeVersion-win-$arch.zip" "$dir\node.new"
      Move-Folder "$dir\node.new\node-$nodeVersion-win-$arch" "$dir\node"
      Remove-Folder "$dir\node.new"
    }
  }

  Write-Host 'vbie: downloading the agent gateway...'
  Expand-Download "$editor/agent-gateway.tgz" "$dir\gateway.new"
  if (-not (Test-Path "$dir\gateway.new\server.js")) { throw 'vbie: the download did not contain the gateway.' }
  Stop-Gateway
  Move-Folder "$dir\gateway.new" "$dir\gateway"

  $start = @'
# Written by the vbie installer, started at sign-in. Runs the agent gateway and starts it again if it ends.
$env:VBIE_AI_ORIGIN = '<EDITOR>'
$env:VBIE_AI_PORT = '<PORT>'
# The gateway starts claude, codex and agy: their installers' folders come first, because this PATH does not follow later installs.
$env:PATH = "$env:USERPROFILE\.local\bin;$env:LOCALAPPDATA\Programs\OpenAI\Codex\bin;$env:LOCALAPPDATA\agy\bin;$env:APPDATA\npm;$env:PATH"
$log = "$PSScriptRoot\gateway.log"
while ($true) {
  if (Test-Path $log) { Move-Item $log "$log.old" -Force }
  $gateway = Start-Process '<NODE>' "`"$PSScriptRoot\gateway\server.js`"" -NoNewWindow -PassThru -RedirectStandardError $log
  $gateway.WaitForExit()
  Start-Sleep -Seconds 5
}
'@
  $quotedNode = [Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent($node)
  $start = $start.Replace('<EDITOR>', $editor).Replace('<PORT>', $port).Replace('<NODE>', $quotedNode)
  # 5.1 reads a script as UTF-8 only with a byte order mark.
  [IO.File]::WriteAllText("$dir\start.ps1", $start, (New-Object Text.UTF8Encoding $true))

  $powershell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
  $arguments = "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$dir\start.ps1`""
  if (-not (Test-Path $runKey)) { New-Item $runKey | Out-Null }
  # Through conhost: Windows Terminal, when it is the default, would keep its window open. Before Windows 10 2004 there
  # is no such default, and conhost loses the quotes around a folder with spaces.
  $console = if ([Environment]::OSVersion.Version.Build -ge 19041) { "`"$env:SystemRoot\System32\conhost.exe`" " } else { '' }
  New-ItemProperty $runKey $runName -Value "$console`"$powershell`" $arguments" -Force | Out-Null

  # PowerShell 7's module folders would stop 5.1, and the installers the gateway runs in it, from finding their commands.
  $modules = $env:PSModulePath
  $env:PSModulePath = $null
  try { Start-Process $powershell $arguments -WindowStyle Hidden } finally { $env:PSModulePath = $modules }

  for ($try = 1; -not (Test-Gateway); $try++) {
    if ($try -ge 40) { throw "vbie: the agent gateway did not start. See $dir\gateway.log." }
    Start-Sleep -Milliseconds 500
  }
  Write-Host "vbie: the agent gateway is running on 127.0.0.1:$port. Go back to the editor."
}
