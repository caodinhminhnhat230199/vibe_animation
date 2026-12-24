# Tests install.ps1 on a real Windows (the `windows` job in ci.yml). It changes the current user's sign-in entries
# and ~\.vbie, so run it only on a throwaway machine:
#   scripts/package-agent-gateway.sh site
#   pwsh packages/agent-gateway/install/test-install.ps1 -Site site [-Vendors]
# -Vendors also installs Claude Code, Codex and Antigravity through the gateway, as the editor's buttons do.
param([Parameter(Mandatory)][string]$Site, [switch]$Vendors)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This test installs and removes software. Set CI=1 to run it on a throwaway machine.' }

$editor = 'http://127.0.0.1:5199'
$gateway = 'http://127.0.0.1:8787'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$runName = 'vbie-agent-gateway'
$origin = @{ Origin = $editor }

function Test-Health { try { (Invoke-RestMethod "$gateway/health" -TimeoutSec 2).ok -eq $true } catch { $false } }
function Wait-Until($what, [scriptblock]$check, $seconds = 30) {
  $end = (Get-Date).AddSeconds($seconds)
  while (-not (& $check)) {
    if ((Get-Date) -gt $end) { throw "FAILED: $what" }
    Start-Sleep -Milliseconds 500
  }
  Write-Host "ok: $what"
}
function Assert($what, $value) { if (-not $value) { throw "FAILED: $what" }; Write-Host "ok: $what" }
function Get-Gateway { Get-CimInstance Win32_Process -Filter "Name = 'node.exe'" | Where-Object { "$($_.CommandLine)" -like '*\.vbie\gateway\server.js*' } }
function Get-Supervisor { Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe'" | Where-Object { "$($_.CommandLine)" -like '*\.vbie\start.ps1*' } }
# What a user does: paste the editor's command into a new window.
function Invoke-Pasted($shell, $command) {
  & $shell -NoProfile -Command $command
  if ($LASTEXITCODE -ne 0) { throw "FAILED: $shell $command" }
}
$install = "`$env:VBIE_EDITOR='$editor'; irm $editor/install.ps1 | iex"
$uninstall = "`$env:VBIE_UNINSTALL='1'; irm $editor/install.ps1 | iex"
function Assert-Removed($folder) {
  Assert 'uninstall removes the folder' (-not (Test-Path $folder))
  Assert 'uninstall removes the sign-in entry' (-not (Get-ItemProperty $runKey -Name $runName -ErrorAction SilentlyContinue))
  Assert 'uninstall stops the gateway' (-not (Test-Health) -and -not (Get-Gateway) -and -not (Get-Supervisor))
}

$web = Start-Process python -ArgumentList '-m', 'http.server', '5199', '--bind', '127.0.0.1', '--directory', "`"$((Resolve-Path $Site).Path)`"" -PassThru -WindowStyle Hidden
$realProfile = $env:USERPROFILE
$realPath = $env:PATH
try {
  Wait-Until 'the test site answers' { try { (Invoke-WebRequest "$editor/install.ps1" -TimeoutSec 2).StatusCode -eq 200 } catch { $false } }

  Write-Host '--- no Node on this computer, and a user folder with a space and accents'
  $env:USERPROFILE = Join-Path $env:RUNNER_TEMP "Nguy$([char]0x1EC5)n V$([char]0x0103)n A"
  New-Item -ItemType Directory -Force $env:USERPROFILE | Out-Null
  $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot\System32\WindowsPowerShell\v1.0"
  Invoke-Pasted powershell $install
  Assert 'the gateway runs on its own Node' ((Get-Gateway).ExecutablePath -eq "$env:USERPROFILE\.vbie\node\node.exe")
  Invoke-Pasted powershell $uninstall
  Assert-Removed "$env:USERPROFILE\.vbie"
  $env:USERPROFILE = $realProfile
  $env:PATH = $realPath

  foreach ($shell in 'powershell', 'pwsh') {
    Write-Host "--- $shell, over a running gateway the second time"
    Invoke-Pasted $shell $install
    Assert 'the gateway answers' (Test-Health)
    Assert 'one gateway and one supervisor run' (@(Get-Gateway).Count -eq 1 -and @(Get-Supervisor).Count -eq 1)
    $agents = (Invoke-RestMethod "$gateway/v1/agent/local" -Headers $origin).agents
    Assert 'the editor can read the agent list' (@($agents).Count -eq 3)
  }

  Write-Host '--- the gateway comes back'
  $before = (Get-Gateway).ProcessId
  Stop-Process -Id $before -Force
  Wait-Until 'a gateway that ended is started again' { (Test-Health) -and (Get-Gateway).ProcessId -ne $before }
  Get-Supervisor | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
  Get-Gateway | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
  Wait-Until 'the gateway is stopped' { -not (Test-Health) }
  $entry = (Get-ItemProperty $runKey).$runName
  Assert 'the sign-in entry fits the 260 characters Windows allows' ($entry.Length -le 260)
  # The way Windows starts it at sign-in: the entry is one command line.
  Invoke-CimMethod Win32_Process -MethodName Create -Arguments @{ CommandLine = $entry } | Out-Null
  Wait-Until 'the sign-in entry starts the gateway' { Test-Health }

  Write-Host '--- a port that another gateway holds'
  Copy-Item "$env:USERPROFILE\.vbie\gateway" "$env:RUNNER_TEMP\other" -Recurse -Force
  $env:VBIE_AI_PORT = '8788'
  $other = Start-Process node "`"$env:RUNNER_TEMP\other\server.js`"" -PassThru -WindowStyle Hidden
  Wait-Until 'the other gateway runs' { try { (Invoke-RestMethod 'http://127.0.0.1:8788/health' -TimeoutSec 2).ok } catch { $false } }
  $said = & powershell -NoProfile -Command $install 2>&1 | Out-String
  Assert 'the installer says that the port is taken' ($LASTEXITCODE -ne 0 -and ($said -replace '\s+', ' ') -match 'another agent gateway is using port 8788')
  Assert 'and leaves the other gateway running' (-not $other.HasExited)
  Stop-Process -Id $other.Id -Force
  Remove-Item Env:VBIE_AI_PORT
  Invoke-Pasted powershell $install
  Assert 'the gateway is back on its own port' (Test-Health)

  if ($Vendors) {
    Write-Host '--- the agent apps, through the editor''s buttons'
    # From PowerShell 7 on purpose: its module folders must not reach the installers, which run in 5.1.
    Invoke-Pasted pwsh $install
    foreach ($provider in 'claude', 'codex', 'gemini') {
      Invoke-RestMethod "$gateway/v1/agent/local/install" -Method Post -Headers $origin -ContentType 'application/json' -Body "{`"provider`":`"$provider`"}" | Out-Null
    }
    foreach ($provider in 'claude', 'codex', 'gemini') {
      Wait-Until "$provider is installed" {
        $agent = (Invoke-RestMethod "$gateway/v1/agent/local" -Headers $origin).agents | Where-Object provider -EQ $provider
        if ($agent.job.state -eq 'failed') { throw "FAILED: installing ${provider}: $($agent.job.detail)" }
        if ($agent.installed) { Write-Host "    $($agent.version)" }
        $agent.installed -and -not $agent.job
      } 420
    }
    Write-Host '--- a run without a sign-in reaches each app, which says so itself'
    foreach ($provider in 'claude', 'codex', 'gemini') {
      $body = "{`"provider`":`"$provider`",`"prompt`":`"Hi`",`"allowedTools`":[`"create_shape`"]}"
      $lines = (Invoke-WebRequest "$gateway/v1/agent/byok" -Method Post -Headers $origin -ContentType 'application/json' -Body $body -TimeoutSec 120).Content
      if ($lines -is [byte[]]) { $lines = [Text.Encoding]::UTF8.GetString($lines) }
      Write-Host "    $provider $(($lines.Trim() -split "`n")[-1])"
      Assert "$provider was started and answered" ($lines -match '"type":"(error|done)"' -and $lines -notmatch 'cliMissing|spawn |ENAMETOOLONG')
    }
  }

  Write-Host '--- uninstall'
  Invoke-Pasted powershell $uninstall
  Assert-Removed "$env:USERPROFILE\.vbie"
  Write-Host 'WINDOWS_INSTALL_OK'
} catch {
  $_ | Out-String | Write-Host
  Get-ChildItem "$env:USERPROFILE\.vbie\gateway.log*" -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "== $_"; Get-Content $_ -Tail 40 }
  exit 1
} finally {
  Stop-Process -Id $web.Id -Force -ErrorAction SilentlyContinue
}
