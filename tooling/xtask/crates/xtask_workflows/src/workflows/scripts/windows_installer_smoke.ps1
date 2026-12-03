$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Installs the built installer the way a user's machine would run it and
# checks what it registered. With LAUNCH=true it then checks the Start menu
# shortcut carries the AppUserModelID Macro's notifications use (APP_ID),
# launches Macro, checks that it and WebView2 start and stay up for 30 seconds,
# and uninstalls. With DEVTOOLS_PORT set (the unsigned pull request build, which
# opens WebView2's DevTools port) it also checks the page loaded and that a
# notification's launch URI opens that notification, whether Macro was closed
# or running; without it, a build that may be released, WebView2 must have
# started without a debugging port. INSTALLER is the
# installer's path, which may be a wildcard matching one file;
# EXPECT_SIGNED=true also requires a valid Authenticode signature on it and on
# what it installs.

$installers = @(Get-Item -Path $env:INSTALLER -ErrorAction SilentlyContinue)
if ($installers.Count -ne 1) { throw "Expected one installer at $env:INSTALLER, found $($installers.Count)" }
$installer = $installers[0].FullName

function Assert-Signed([string] $Path) {
  $signature = Get-AuthenticodeSignature -FilePath $Path
  if ($signature.Status -ne 'Valid') { throw "$Path is not validly signed: $($signature.Status) $($signature.StatusMessage)" }
  Write-Output "Signed by $($signature.SignerCertificate.Subject): $Path"
}

$expectSigned = $env:EXPECT_SIGNED -eq 'true'
if ($expectSigned) { Assert-Signed $installer }

# /S: silent. Per-user, so no elevation; this also installs WebView2 if the
# runner lacks it, through the bootstrapper the installer carries.
$install = Start-Process -FilePath $installer -ArgumentList '/S' -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "Installer exited with $($install.ExitCode)" }

# The macro:// handler sign-in callbacks return through, written to HKCU.
$commandKey = 'HKCU:\Software\Classes\macro\shell\open\command'
if (-not (Test-Path $commandKey)) { throw 'The installer did not register the macro:// scheme' }
$command = (Get-ItemProperty -Path $commandKey).'(default)'
# The callback URI must reach the app as its argument.
if ($command -notmatch '^"([^"]+\.exe)"\s+"%1"$') { throw "Unexpected macro:// command: $command" }
$app = $Matches[1]
$installDir = Split-Path $app
Write-Output "Installed $app"
foreach ($file in @($app, (Join-Path $installDir 'macrod.exe'))) {
  if (-not (Test-Path $file)) { throw "Missing installed file $file" }
  if ($expectSigned) { Assert-Signed $file }
}

if ($env:LAUNCH -ne 'true') {
  Write-Output 'Installed; the launch check runs on a runner that can start WebView2'
  exit 0
}

# What the runner offers WebView2, so a runtime that cannot start can be told
# apart from a fault in Macro. Never fails the check.
try {
  $os = Get-CimInstance Win32_OperatingSystem
  $installation = Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' -Name InstallationType -ErrorAction SilentlyContinue
  $runtime = foreach ($key in @(
      'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
      'HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    )) {
    if (Test-Path $key) { "$key = $(Get-ItemPropertyValue $key -Name pv -ErrorAction SilentlyContinue)" }
  }
  $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
  $elevated = ([Security.Principal.WindowsPrincipal]$identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  Write-Output "Runner: $($os.Caption) $($os.Version) ($installation), session $((Get-Process -Id $PID).SessionId), interactive $([Environment]::UserInteractive), elevated $elevated"
  Write-Output "WebView2 runtime: $(if ($runtime) { $runtime -join '; ' } else { 'not registered' })"
} catch {
  Write-Output "Could not describe the runner: $_"
}

# Windows shows a toast only under an AppUserModelID a Start menu shortcut
# carries, and Macro shows its toasts under its identifier (APP_ID).
$programs = [Environment]::GetFolderPath('Programs')
$wsh = New-Object -ComObject WScript.Shell
$shortcuts = @(Get-ChildItem -Path $programs -Filter '*.lnk' -Recurse |
    Where-Object { $wsh.CreateShortcut($_.FullName).TargetPath -eq $app })
if ($shortcuts.Count -eq 0) { throw "No Start menu shortcut opens $app" }
$shortcut = $shortcuts[0]
$shortcutItem = (New-Object -ComObject Shell.Application).Namespace($shortcut.DirectoryName).ParseName($shortcut.Name)
$appId = $shortcutItem.ExtendedProperty('System.AppUserModel.ID')
if ($appId -ne $env:APP_ID) { throw "The shortcut $($shortcut.FullName) carries AppUserModelID '$appId', not $($env:APP_ID): Windows would not show Macro's notifications" }
# Without a toast activator on the shortcut, Windows drops the notifications
# from Action Center once their banner goes (installer-hooks.nsh).
$activator = $shortcutItem.ExtendedProperty('System.AppUserModel.ToastActivatorCLSID')
if ("$activator".Trim('{}') -ne $env:TOAST_ACTIVATOR_CLSID.Trim('{}')) { throw "The shortcut $($shortcut.FullName) carries toast activator '$activator' ($(if ($null -eq $activator) { 'none' } else { $activator.GetType().FullName })), not $($env:TOAST_ACTIVATOR_CLSID): Action Center would not keep Macro's notifications" }
Write-Output "Start menu shortcut $($shortcut.FullName) carries AppUserModelID $appId and toast activator $activator"

# A click on a notification opens the toast's launch URI through the macro://
# handler above. The pull request build therefore starts the way a click starts
# a closed Macro: with the URI as its one argument, the handler's command line,
# run directly so its log is kept. Once its page loads it is opened again, the
# way a click reaches a running Macro (below).
$devtools = [bool]$env:DEVTOOLS_PORT
$coldId = [guid]::NewGuid().ToString()

$env:RUST_BACKTRACE = '1'
# The app's log and any panic go to its standard streams; keep them to show
# when the check fails.
$stdout = Join-Path $env:RUNNER_TEMP 'macro-stdout.log'
$stderr = Join-Path $env:RUNNER_TEMP 'macro-stderr.log'
$start = @{ FilePath = $app; PassThru = $true; RedirectStandardOutput = $stdout; RedirectStandardError = $stderr }
if ($devtools) { $start.ArgumentList = "`"macro:///notification?notificationId=$coldId`"" }
$process = Start-Process @start
$exeName = Split-Path $app -Leaf

# Polls $Condition every 2 seconds until it holds or $Seconds pass; fails as
# soon as Macro exits.
function Wait-ForCondition([int] $Seconds, [scriptblock] $Condition) {
  $deadline = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $deadline) {
    if (& $Condition) { return $true }
    if ($process.HasExited) { throw "Macro exited with $($process.ExitCode)" }
    Start-Sleep -Seconds 2
  }
  return [bool](& $Condition)
}

# Whether Macro's log says it opened the notification. Macro still writes the
# log, so share it while reading. The log is colored, so escape codes may stand
# between the message and the id.
function Test-OpenedNotification([string] $NotificationId) {
  if (-not (Test-Path $stderr)) { return $false }
  $reader = [IO.StreamReader]::new([IO.FileStream]::new($stderr, 'Open', 'Read', 'ReadWrite'))
  try { $log = $reader.ReadToEnd() } finally { $reader.Dispose() }
  return $log -match "(?s)Opening notification.{0,300}?$([regex]::Escape($NotificationId))"
}

# Evaluates $Expression in the page over its DevTools socket, awaiting a
# promise. Returns its value, or $null when the page answers with an error (it
# was navigating or reloading).
$devtoolsRequest = 0
function Invoke-PageExpression($Socket, [string] $Expression, [Threading.CancellationToken] $Token) {
  $script:devtoolsRequest++
  $id = $script:devtoolsRequest
  $request = @{ id = $id; method = 'Runtime.evaluate'; params = @{ expression = $Expression; returnByValue = $true; awaitPromise = $true } } | ConvertTo-Json -Compress -Depth 4
  $bytes = [Text.Encoding]::UTF8.GetBytes($request)
  $Socket.SendAsync([ArraySegment[byte]]::new($bytes), 'Text', $true, $Token).Wait()
  while ($true) {
    $message = [IO.MemoryStream]::new()
    do {
      $buffer = [byte[]]::new(65536)
      $receive = $Socket.ReceiveAsync([ArraySegment[byte]]::new($buffer), $Token)
      $receive.Wait()
      $message.Write($buffer, 0, $receive.Result.Count)
    } while (-not $receive.Result.EndOfMessage)
    $frame = [Text.Encoding]::UTF8.GetString($message.ToArray()) | ConvertFrom-Json
    # Skip events; only our reply carries our id.
    if ($frame.PSObject.Properties['id'] -and $frame.id -eq $id) { break }
  }
  if ($frame.PSObject.Properties['result'] -and $frame.result.result.PSObject.Properties['value']) { return $frame.result.result.value }
  return $null
}

# Macro's toast for $NotificationId in the notification history, as
# "<activationType> <launch URI>", or $null. WinRT is reachable from Windows
# PowerShell, not pwsh.
$historyOutput = ''
function Get-ToastLaunch([string] $NotificationId) {
  $read = {
    param($AppId)
    $null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
    foreach ($toast in [Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory($AppId)) {
      $root = $toast.Content.DocumentElement
      "$($root.GetAttribute('activationType')) $($root.GetAttribute('launch'))"
    }
  }
  $deadline = (Get-Date).AddSeconds(10)
  do {
    try {
      $launches = @(powershell.exe -NoProfile -NonInteractive -Command $read -args $env:APP_ID 2>&1)
    } catch {
      $launches = @("$_")
    }
    $script:historyOutput = $launches -join '; '
    $launch = $launches | Where-Object { "$_" -like "*notificationId=$NotificationId*" } | Select-Object -First 1
    if ($launch) { return "$launch" }
    Start-Sleep -Seconds 1
  } while ((Get-Date) -lt $deadline)
  return $null
}

try {
  # WebView2's browser process for Macro: the one without a --type= switch.
  $browser = $null
  $deadline = (Get-Date).AddSeconds(120)
  while (-not $browser -and (Get-Date) -lt $deadline) {
    if ($process.HasExited) { throw "Macro exited with $($process.ExitCode) before WebView2 started" }
    Start-Sleep -Seconds 2
    $browser = Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" |
      Where-Object { $_.CommandLine -like "*--webview-exe-name=$exeName *" -and $_.CommandLine -notmatch '--type=' } |
      Select-Object -First 1
  }
  if (-not $browser) { throw 'WebView2 did not start for Macro within 120 seconds' }
  Write-Output "WebView2 started: $($browser.CommandLine)"

  if (-not $devtools) {
    if ($browser.CommandLine -match '--remote-debugging') { throw 'This build opens the WebView2 DevTools port, which only the pull request build may' }
  } else {
    $port = [int]$env:DEVTOOLS_PORT
    if ($browser.CommandLine -notmatch "--remote-debugging-port=$port\b") { throw "WebView2 did not get --remote-debugging-port=$port" }
    $page = $null
    $targets = $null
    $devtoolsError = 'never polled'
    $deadline = (Get-Date).AddSeconds(120)
    while (-not $page -and (Get-Date) -lt $deadline) {
      if ($process.HasExited) { throw "Macro exited with $($process.ExitCode) before its page loaded" }
      Start-Sleep -Seconds 2
      try {
        $targets = Invoke-RestMethod -Uri "http://127.0.0.1:$port/json/list" -TimeoutSec 5
        $devtoolsError = $null
        $page = $targets | Where-Object { $_.type -eq 'page' -and $_.url -like 'https://tauri.localhost/*' } | Select-Object -First 1
      } catch {
        # DevTools is not listening until WebView2 has started.
        $devtoolsError = "$_"
      }
    }
    if (-not $page) {
      $seen = if ($devtoolsError) { "DevTools unreachable: $devtoolsError" } else { "targets: $($targets | Select-Object type, url | ConvertTo-Json -Compress)" }
      throw "No Macro page at https://tauri.localhost within 120 seconds ($seen)"
    }

    # Wait for the app to render text: an origin the protocol handler rejects,
    # or a bundle that fails to start, leaves the document empty. Socket calls
    # share a deadline, one for the page load and one, longer than every wait
    # after it together, for the activation checks, so a page that stops
    # answering fails the check instead of holding the job.
    $loadTimeout = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(90))
    $timeout = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(400))
    $socket = [System.Net.WebSockets.ClientWebSocket]::new()
    try {
      $result = $null
      $loaded = $false
      try {
        $socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, $loadTimeout.Token).Wait()
        while (-not $loaded -and -not $loadTimeout.IsCancellationRequested) {
          if ($process.HasExited) { throw "Macro exited with $($process.ExitCode) while its page loaded" }
          $value = Invoke-PageExpression $socket 'JSON.stringify({ href: location.href, state: document.readyState, text: (document.body ? document.body.innerText : "").trim().length })' $loadTimeout.Token
          if ($null -ne $value) {
            $result = $value | ConvertFrom-Json
            $loaded = $result.state -eq 'complete' -and $result.text -gt 0 -and $result.href -like 'https://tauri.localhost/*'
          }
          if (-not $loaded) { Start-Sleep -Seconds 2 }
        }
      } catch {
        if (-not $loadTimeout.IsCancellationRequested) { throw }
      }
      if (-not $loaded) { throw "Macro's page did not load at https://tauri.localhost within 90 seconds: $($result | ConvertTo-Json -Compress)" }
      Write-Output "Page loaded: $($result | ConvertTo-Json -Compress)"

      # Cold: Macro hands the URI it started with to the page once the page
      # listens for navigation.
      if (-not (Wait-ForCondition 60 { Test-OpenedNotification $coldId })) { throw "Macro did not open notification $coldId, which it was launched with" }
      Write-Output "Cold launch opened notification $coldId"

      # Warm: from here on, record what the page's navigation listener receives.
      $listening = Invoke-PageExpression $socket @'
(() => {
  const tauri = window.__TAURI_INTERNALS__;
  window.__smokeNavigations = [];
  return tauri.invoke('plugin:event|listen', {
    event: 'navigate',
    target: { kind: 'Any' },
    handler: tauri.transformCallback((event) => window.__smokeNavigations.push(event.payload)),
  }).then(() => true);
})()
'@ $timeout.Token
      if ($listening -ne $true) { throw 'Could not listen for navigate events in the page' }

      # Best effort: show a real toast and open the launch URI the notification
      # history holds for it, which is what a click opens. A hosted runner's
      # session may refuse toasts or keep no history; either leaves the URI the
      # toast would carry, with a warning for each.
      $warmId = [guid]::NewGuid().ToString()
      $warmUri = "macro:///notification?notificationId=$warmId"
      $shown = Invoke-PageExpression $socket "window.__TAURI_INTERNALS__.invoke('send_windows_notification', { title: 'Macro smoke check', body: 'Notification activation', notificationId: '$warmId', silent: true }).then(() => 'shown', (error) => 'failed: ' + error)" $timeout.Token
      if ($shown -ne 'shown') {
        Write-Output "::warning::Could not show a toast ($shown); opening the URI it would carry"
      } else {
        $toast = Get-ToastLaunch $warmId
        if ($toast) {
          # Windows opens the launch URI on a click only for protocol activation.
          $activationType, $launch = $toast -split ' ', 2
          if ($activationType -ne 'protocol') { throw "The toast's activationType is '$activationType', not protocol: a click would not open $launch" }
          $warmUri = $launch
          Write-Output "Toast launch URI from the notification history: $launch"
        } else {
          Write-Output "::warning::The toast is not in the notification history ($historyOutput); opening the URI it would carry"
        }
      }

      # Open it through the shell, as a click does. A second Macro must hand it
      # to this one and exit, and this page must receive it.
      Start-Process -FilePath $warmUri
      $received = Wait-ForCondition 60 {
        $navigations = Invoke-PageExpression $socket 'JSON.stringify(window.__smokeNavigations ?? [])' $timeout.Token
        if ($null -eq $navigations) { return $false }
        $opened = @($navigations | ConvertFrom-Json | Where-Object { $_.path -eq '/notification' -and $_.query -like "*notificationId=$warmId*" })
        $opened.Count -gt 0 -and (Test-OpenedNotification $warmId)
      }
      if (-not $received) { throw "The running Macro did not open notification $warmId from $warmUri" }
      $null = Wait-ForCondition 30 { @(Get-Process | Where-Object { $_.Path -eq $app }).Count -eq 1 }
      $running = @(Get-Process | Where-Object { $_.Path -eq $app })
      if ($running.Count -ne 1 -or $running[0].Id -ne $process.Id) { throw "Expected only the first Macro running, found processes $(($running | ForEach-Object { $_.Id }) -join ', ')" }
      Write-Output "Warm launch opened notification $warmId in the running Macro"
    } catch {
      if ($timeout.IsCancellationRequested) { throw "Macro's page stopped answering DevTools: $_" }
      throw
    } finally {
      $socket.Dispose()
      $loadTimeout.Dispose()
      $timeout.Dispose()
    }
  }

  $until = (Get-Date).AddSeconds(30)
  while ((Get-Date) -lt $until) {
    Start-Sleep -Seconds 2
    if ($process.HasExited) { throw "Macro exited with $($process.ExitCode) after WebView2 started" }
    if (-not (Get-Process -Id $browser.ProcessId -ErrorAction SilentlyContinue)) { throw 'WebView2 exited while Macro ran' }
  }
  Write-Output 'Macro and WebView2 stayed up for 30 seconds'
} catch {
  # Whether WebView2 started, with which switches, and what it listens on.
  try {
    $browsers = @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'")
    Write-Output "--- $($browsers.Count) msedgewebview2 processes"
    foreach ($browser in $browsers | Where-Object { $_.CommandLine -notmatch '--type=' }) {
      Write-Output "browser $($browser.ProcessId): $($browser.CommandLine)"
      Get-NetTCPConnection -State Listen -OwningProcess $browser.ProcessId -ErrorAction SilentlyContinue |
        ForEach-Object { Write-Output "  listening on $($_.LocalAddress):$($_.LocalPort)" }
    }
  } catch {
    Write-Output "Could not list WebView2 processes: $_"
  }
  foreach ($log in @($stdout, $stderr)) {
    if (Test-Path $log) {
      Write-Output "--- $log (last 200 lines)"
      Get-Content -Path $log -Tail 200
    }
  }
  throw
} finally {
  Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith($installDir, [StringComparison]::OrdinalIgnoreCase) } |
    Stop-Process -Force -ErrorAction SilentlyContinue
  Remove-Item Env:\RUST_BACKTRACE
}

# The uninstaller copies itself elsewhere and returns at once, so wait for its work.
Start-Process -FilePath (Join-Path $installDir 'uninstall.exe') -ArgumentList '/S' -Wait
$deadline = (Get-Date).AddSeconds(60)
while (((Test-Path $app) -or (Test-Path $commandKey)) -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 1 }
if (Test-Path $app) { throw "Uninstall left $app" }
if (Test-Path $commandKey) { throw 'Uninstall left the macro:// scheme registered' }
Write-Output 'Uninstalled'
