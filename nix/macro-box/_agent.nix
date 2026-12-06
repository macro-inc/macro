# The agent teammate (packages/starter-agent on @macro-inc/teammate and packages/muppet): one agent
# per computer. The teammate guest daemon (`teammates_admin guest serve`,
# below) is the harness's way onto the computer: `agent.deliver` writes the
# agent's environment to `agentEnvironment`, and `runtime.install` selects
# its runtime, which the image doesn't carry. Without both nothing runs.
#
# It runs as macro in a hardened system unit: its own home under ~macro/agent
# and nothing else of /home, no privilege gain (so no sudo), no capabilities.
# agent.env reaches it as a systemd credential.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.macro.box.agent;
  json = pkgs.formats.json { };
  user = config.users.users.macro;
  uid = toString user.uid;
  agentEnvironment = "/var/lib/macrod/agent.env";
  # The browser network's own credential: the computer's browser network
  # key, the addresses it needs and the agent's key for its usage reports,
  # which `agent.deliver` writes apart from the agent's environment, root's
  # and 0600, loaded only by macro-agent-browser-net.
  browserNetworkCredential = "/var/lib/macrod/browser-network.env";
  # HOME for the agent: its git config is its own.
  home = "${user.home}/agent";
  workspace = "${home}/workspace";
  state = "${home}/state";
  lastGood = "${state}/last-good";
  failures = "${state}/failed-boots";
  bootHead = "${state}/boot-head";
  restartFile = "${home}/.restart";
  # The teammate guest daemon's credential and state (`teammates_admin guest
  # serve`), root's, on the data disk; masked from the agent's sandbox.
  guestState = "/home/.system/teammate-guest";
  # The volume is mounted at /home. This directory is outside the
  # unprivileged user's home so the image can trust a selection after reboot.
  runtimeBundles = "/home/.macro-agent-runtime";
  # The selected runtime: absent until `runtime.install`, and after an image
  # change until the harness installs one again.
  runtimeSelection = "${runtimeBundles}/current";
  # The first `agent.deliver` of a boot leaves its trace here (root's,
  # world-readable, not a secret), so the agent's first start joins it.
  setupTraceDirectory = "/run/macrod";
  setupTraceparent = "${setupTraceDirectory}/agent-traceparent";
  runtimeControl = "/run/macro-agent-runtime";
  # The agent's browser profile: its logins survive restarts and image
  # updates on the data disk.
  browserProfile = "${home}/browser";
  # 9222 is macro's Chromium on :0. The agent reaches its own Chromium's
  # DevTools on 9223 through the DevTools gate; Chromium itself listens on
  # 9224, which the firewall closes to the agent's group.
  cdpPort = 9223;
  browserCdpUrl = "http://127.0.0.1:${toString cdpPort}";
  browserDevtoolsPort = 9224;
  # The agent's desktop (its bus, AT-SPI and sound) runs outside macro's
  # user session, which would let it out of its sandbox: its sockets live
  # here, and nothing of /run/user/${uid} is in its view.
  desktopRuntime = "/run/macro-agent";
  busAddress = "unix:path=${desktopRuntime}/bus";
  pulseServer = "unix:${desktopRuntime}/pulse/native";
  # Every process of the agent and its desktop has this primary group, and
  # the firewall keeps it off macro's own desktop and browser.
  agentGroup = "macro-agent";
  # macro's own desktop is :0. The agent's clients see :1, which is the
  # display gate's socket; Xvnc itself is :11 on loopback TCP only, which
  # the agent's group can't reach (the firewall below).
  displayNumber = 1;
  display = ":${toString displayNumber}";
  vncPort = 5900 + displayNumber;
  xvncDisplayNumber = 11;
  xvncPort = 6000 + xvncDisplayNumber;
  # While a person drives, the harness writes `driver` here, before the
  # take-over counts; the display gate reads it. Hidden from the agent.
  screenState = "/run/macro-agent-screen";
  gateUser = "macro-agent-xgate";
  # The input gates and what they share, in one store directory: each script
  # imports `macro_agent_gate.py` from beside itself.
  gates = pkgs.runCommand "macro-agent-gates" { } ''
    mkdir $out
    cp ${./files/macro_agent_gate.py} $out/macro_agent_gate.py
    cp ${./files/macro-agent-xgate.py} $out/macro-agent-xgate.py
    cp ${./files/macro-agent-cdpgate.py} $out/macro-agent-cdpgate.py
  '';

  bun = import ./_agent-bun.nix { inherit pkgs; };

  ffmpegX11grab = pkgs.runCommand "ffmpeg-x11grab" { } ''
    mkdir -p $out/bin
    ln -s ${pkgs.ffmpeg-full}/bin/ffmpeg $out/bin/ffmpeg-x11grab
  '';
  # What the runtime runs by name (calls share :1 through ffmpeg-x11grab and
  # record the default sink with parec).
  runtimePath = [
    bun
    pkgs.git
    pkgs.coreutils
    pkgs.chromium
    pkgs.pulseaudio
    pkgs.ffmpeg-headless
    ffmpegX11grab
    # Secrets put a value on :1's clipboard.
    pkgs.xclip
    # For the runtime to run capability scripts and the model's tools with the
    # credentials directory masked (`bwrap --tmpfs /run/credentials`).
    pkgs.bubblewrap
    # Unused since solveCaptcha became plain code; removed with the harness's
    # Fireworks route once a fallback solver replaces it.
    pkgs.opencode
  ];
  scriptVariables = ''
    workspace=${workspace}
    last_good=${lastGood}
    failures=${failures}
    boot_head=${bootHead}
    patches_boot=${state}/patches-boot
    patches_failed=${state}/patches-failed
    max_failed_boots=3
    runtime_bundles=${runtimeBundles}
    runtime_control=${runtimeControl}
    helper=${lib.getExe credentialHelper}
    helper_credentials=/run/credentials/macro-agent.service/agent.env
    setup_traceparent=${setupTraceparent}
    setup_traceparent_used=${state}/setup-traceparent
    computer_image=/run/macro/image
  '';
  credentialHelper = pkgs.writeShellApplication {
    name = "git-credential-agent";
    runtimeInputs = [
      pkgs.gnused
      pkgs.coreutils
    ];
    text = builtins.readFile ./files/agent-env-setting + builtins.readFile ./files/git-credential-agent;
  };
  startAgent = pkgs.writeShellApplication {
    name = "start-agent";
    runtimeInputs = runtimePath ++ [
      pkgs.gnused
      pkgs.diffutils
    ];
    text =
      scriptVariables
      + builtins.readFile ./files/agent-env-setting
      + builtins.readFile ./files/start-agent;
  };
  # The agent's browser network (files/agent-browser-net) runs as its own
  # system user, neither the agent's nor in its group, so the proxy's
  # credentials (its private directory and gost) are out of the agent's
  # reach.
  browserNetUser = "macro-browser-net";
  # Its private directory (0700): the leased setting, gost's config, the
  # failure report not yet taken.
  browserNetPrivate = "/run/macro-browser-net";
  # What the browser should run on, without credentials (0644, in a
  # directory only browserNetUser writes).
  browserNetPublic = "/run/macro-browser-net-public";
  browserNetworkPublished = "${browserNetPublic}/browser.json";
  # Root's snapshot of it as the browser starts (files/agent-browser-check),
  # in /run, which neither the sandbox nor browserNetUser writes.
  browserNetworkApplied = "/run/macro-agent-browser-applied.json";
  # Where the agent's browser capability marks the browser busy
  # (packages/teammate, browser/busy.ts): the switcher moves it from direct
  # to residential only when quiet.
  browserBusy = "${desktopRuntime}/browser-busy";
  # The switcher's request to restart the browser: only a signal, which
  # root never reads, renames or removes.
  browserNetworkSwitch = "${desktopRuntime}/browser-network-switch";
  # Where Chromium reaches the forwarder: systemd holds this loopback port
  # from boot (macro-agent-browser-forwarder.socket), so nothing else can
  # ever listen on it, and relays it as browserNetUser to gost's unix
  # socket in the private directory, which only that user can reach.
  browserForwarderPort = 18118;
  browserForwarderSocket = "${browserNetPrivate}/forwarder.sock";
  browserCommon = builtins.readFile ./files/agent-browser-common;
  checkBrowserNetwork = pkgs.writeShellApplication {
    name = "agent-browser-check";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.jq
    ];
    text = browserCommon + builtins.readFile ./files/agent-browser-check;
  };
  applyBrowserNetwork = pkgs.writeShellApplication {
    name = "agent-browser-apply";
    runtimeInputs = [
      pkgs.coreutils
      config.systemd.package
    ];
    text = builtins.readFile ./files/agent-browser-apply;
  };
  browserNet = pkgs.writeShellApplication {
    name = "agent-browser-net";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.curl
      pkgs.diffutils
      # Summing gost's byte counters for the usage reports.
      pkgs.gawk
      pkgs.gnused
      pkgs.gost
      pkgs.jq
      config.systemd.package
    ];
    text =
      builtins.readFile ./files/agent-env-setting
      + browserCommon
      + builtins.readFile ./files/agent-browser-probe
      + builtins.readFile ./files/agent-browser-net;
  };
  switchBrowser = pkgs.writeShellApplication {
    name = "agent-browser-switch";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.findutils
      pkgs.jq
    ];
    text = browserCommon + builtins.readFile ./files/agent-browser-switch;
  };
  startBrowser = pkgs.writeShellApplication {
    name = "agent-browser";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.jq
    ];
    text = builtins.readFile ./files/agent-browser;
  };
  agentStopped = pkgs.writeShellApplication {
    name = "agent-stopped";
    runtimeInputs = [ pkgs.coreutils ];
    # It uses only some of the shared variables.
    excludeShellChecks = [ "SC2034" ];
    text = scriptVariables + builtins.readFile ./files/agent-stopped;
  };

  # GNOME's interface settings with toolkit-accessibility on by default:
  # computer-use-linux reads Chromium's AT-SPI tree only when that key, or
  # the AT-SPI bus's IsEnabled (which the bus launcher derives from it), says
  # accessibility is on. There is no dconf, so the default is the value.
  accessibilitySettings =
    pkgs.runCommand "agent-accessibility-settings" { nativeBuildInputs = [ pkgs.glib ]; }
      ''
        mkdir -p $out
        cp ${pkgs.glib.getSchemaPath pkgs.gsettings-desktop-schemas}/*.xml $out/
        printf '[org.gnome.desktop.interface]\ntoolkit-accessibility=true\n' > $out/90_macro-agent.gschema.override
        glib-compile-schemas --strict $out
      '';

  # computer-use-linux reads :1 and AT-SPI on the agent's bus as it starts. A
  # computer restored for a new agent starts that desktop only once the agent
  # is healthy (or after 30 s), and a wake can come first: wait for both
  # sockets, at most 45 s, then start it anyway (it fails as before).
  computerUseWhenReady = pkgs.writeShellScript "computer-use-when-ready" ''
    for _ in {1..180}; do
      if [ -S /tmp/.X11-unix/X${toString displayNumber} ] && [ -S ${desktopRuntime}/bus ]; then
        break
      fi
      ${pkgs.coreutils}/bin/sleep 0.25
    done
    exec ${lib.getExe cfg.computerUse.package} "$@"
  '';

  # Stdio MCP servers the runtime gives every wake.
  mcpServers = {
    computer-use-linux = {
      type = "stdio";
      command = "${computerUseWhenReady}";
      args = [ "mcp" ];
      env = desktopEnvironment // {
        # The agent's desktop is plain X11 under Openbox. Without the session
        # type the server sends pointer input through ydotool, which isn't
        # there: every click that isn't an accessibility action failed.
        COMPUTER_USE_LINUX_SCREENSHOT_BACKEND = "x11";
        XDG_SESSION_TYPE = "x11";
      };
    };
  };

  # What every process on the agent's desktop sees.
  desktopEnvironment = {
    DISPLAY = display;
    XDG_RUNTIME_DIR = desktopRuntime;
    DBUS_SESSION_BUS_ADDRESS = busAddress;
    PULSE_SERVER = pulseServer;
    GSETTINGS_SCHEMA_DIR = accessibilitySettings;
    # Chromium and GTK expose AT-SPI trees for computer use.
    ACCESSIBILITY_ENABLED = "1";
  };

  environment = desktopEnvironment // {
    HOME = home;
    AGENT_SHELL = "1";
    AGENT_WORKSPACE = workspace;
    # %d: the unit's credentials directory, where LoadCredential puts agent.env.
    MUPPET_CREDENTIALS_FILE = "%d/agent.env";
    MUPPET_LAST_GOOD_FILE = lastGood;
    MUPPET_RESTART_FILE = restartFile;
    MUPPET_MCP_SERVERS_JSON = builtins.toJSON mcpServers;
    # The agent's Chromium on its desktop, for muppet's browser utility.
    MUPPET_BROWSER_CDP_URL = browserCdpUrl;
    # Where its browser capability marks the browser busy.
    MUPPET_BROWSER_BUSY_DIRECTORY = browserBusy;
    # Root's snapshot of the network the browser started on, for the
    # runtime's spans (`browser.exit`).
    MUPPET_BROWSER_NETWORK_FILE = browserNetworkApplied;
    LIVEKIT_FFMPEG_PATH = lib.getExe pkgs.ffmpeg-headless;
    # LiveKit's native modules link libstdc++.
    LD_LIBRARY_PATH = "${pkgs.stdenv.cc.cc.lib}/lib";
  };

  # The agent and every unit of its desktop: macro's uid with the agent's
  # group, of /home and /run/user only its own home, no privilege gain, and
  # one /tmp shared by them (only the :1 socket in it). The desktop units
  # restart on their own.
  sandbox = {
    Slice = "macro-agent.slice";
    User = "macro";
    Group = agentGroup;
    UMask = "0077";
    NoNewPrivileges = true;
    CapabilityBoundingSet = "";
    AmbientCapabilities = "";
    ProtectSystem = "strict";
    ProtectHome = "tmpfs";
    # The display gate's driver file: macro owns the directory (the guest
    # daemon writes it as macro's), and the agent runs as macro too, so only
    # the mask keeps it out.
    # No "-": the agent doesn't start rather than start without the mask.
    InaccessiblePaths = [
      screenState
      # With no data disk, harnessd's state is outside the masked /home.
      "-${config.macro.box.harnessd.stateDirectory}"
      # ProtectHome=tmpfs hides it already; this keeps it hidden should the
      # sandbox ever bind more of /home. "-": absent until the first claim.
      "-${guestState}"
    ];
    BindPaths = [ home ];
    ReadWritePaths = [ desktopRuntime ];
    PrivateTmp = true;
    PrivateDevices = true;
    ProtectKernelTunables = true;
    ProtectKernelModules = true;
    ProtectKernelLogs = true;
    ProtectControlGroups = true;
    ProtectClock = true;
    ProtectHostname = true;
    ProtectProc = "invisible";
    RestrictSUIDSGID = true;
    RestrictRealtime = true;
    LockPersonality = true;
    SystemCallArchitectures = "native";
    RestrictAddressFamilies = [
      "AF_UNIX"
      "AF_INET"
      "AF_INET6"
      "AF_NETLINK"
    ];
    # Not RestrictNamespaces (Chromium's sandbox makes user namespaces) or
    # MemoryDenyWriteExecute (bun and V8 JIT).
    Restart = "always";
    RestartSec = 2;
  };
  hardening = sandbox // {
    BindReadOnlyPaths = [ runtimeBundles ];
    ReadWritePaths = sandbox.ReadWritePaths ++ [ "${runtimeControl}/receipts" ];
    MemoryMax = "75%";
    TasksMax = 4096;
    LoadCredential = "agent.env:${agentEnvironment}";
    RestartSec = 5;
    RestartSteps = 5;
    RestartMaxDelaySec = 60;
  };
  # Not ordered after its desktop (macro-agent-desktop.target), which an
  # agent computer restored from the golden snapshot starts only once the
  # agent has started. JoinsNamespaceOf is symmetric: whichever of them
  # starts first makes the /tmp the other joins.
  agentUnit = {
    wants = [ "network-online.target" ];
    after = [ "network-online.target" ];
    path = runtimePath ++ [
      "/run/wrappers"
      "/run/current-system/sw"
      # Last: what the teammate installs with Home Manager (`_home.nix`)
      # adds tools, never replaces the image's.
      "${home}/.nix-profile"
    ];
    inherit environment;
    unitConfig = {
      # Its environment (`agent.deliver`) and a runtime (`runtime.install`).
      ConditionPathExists = [
        agentEnvironment
        runtimeSelection
      ];
      StartLimitIntervalSec = 0;
      JoinsNamespaceOf = "macro-agent-display.service";
    };
  };

  # The apps the agent's desktop ships. Openbox's menu lists these and
  # nothing else: its packaged menu offered editors the image doesn't have,
  # and each failed with "No such file or directory".
  desktopApps = [
    {
      label = "Text editor";
      # A small GTK text editor, which the desktop tools drive through its
      # accessibility tree. Its polkit "open as root" action can't serve the
      # agent (NoNewPrivileges, no SUID), and its build has no switch to
      # leave it out.
      package = pkgs.mousepad;
    }
  ];
  # First in Openbox's XDG_CONFIG_DIRS: the menu comes from here, rc.xml
  # still from the package, and what the menu starts keeps /etc/xdg.
  openboxMenu = pkgs.writeTextDir "openbox/menu.xml" ''
    <?xml version="1.0" encoding="UTF-8"?>
    <openbox_menu xmlns="http://openbox.org/3.4/menu">
      <menu id="root-menu" label="Openbox 3">
    ${lib.concatMapStrings (
      app:
      "    <item label=\"${app.label}\"><action name=\"Execute\"><execute>${lib.getExe app.package}</execute></action></item>\n"
    ) desktopApps}  </menu>
    </openbox_menu>
  '';

  desktopUnits = [
    "macro-agent-display.service"
    "macro-agent-xgate.service"
    "macro-agent-cdpgate.service"
    "macro-agent-openbox.service"
    "macro-agent-bus.service"
    "macro-agent-sound.service"
    "macro-agent-browser.service"
  ];
  # A unit of the agent's desktop (macro-agent-desktop.target wants it); all
  # but the display join its /tmp.
  desktopService =
    description: service: extra:
    {
      inherit description;
      environment = desktopEnvironment // {
        HOME = home;
      };
      unitConfig = {
        StartLimitIntervalSec = 0;
      }
      // lib.optionalAttrs (description != displayDescription) {
        JoinsNamespaceOf = "macro-agent-display.service";
      };
      serviceConfig = sandbox // service;
    }
    // extra;
  displayDescription = "Agent teammate display (Xvnc ${display} on 127.0.0.1:${toString vncPort})";
  afterDisplay = {
    bindsTo = [ "macro-agent-display.service" ];
    after = [
      "macro-agent-display.service"
      "macro-agent-xgate.service"
    ];
    wants = [ "macro-agent-xgate.service" ];
  };
  # The agent's session bus: AT-SPI is activated on it, and nothing else
  # (macro's has systemd's user manager).
  busConfig = pkgs.writeText "macro-agent-bus.conf" ''
    <!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
     "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
    <busconfig>
      <type>session</type>
      <listen>${busAddress}</listen>
      <auth>EXTERNAL</auth>
      <servicedir>${pkgs.at-spi2-core}/share/dbus-1/services</servicedir>
      <policy context="default">
        <allow send_destination="*" eavesdrop="true"/>
        <allow eavesdrop="true"/>
        <allow own="*"/>
      </policy>
    </busconfig>
  '';
  # The agent's sound server: one null sink `agent`, the default, whose
  # monitor a call records; there is no sound card.
  soundConfig = pkgs.writeText "macro-agent-sound.pa" ''
    load-module module-native-protocol-unix socket=${desktopRuntime}/pulse/native auth-anonymous=1
    load-module module-null-sink sink_name=agent sink_properties=device.description=Agent
    set-default-sink agent
  '';
  # Agent restarts and the runtime transaction's switch take one lock, in a
  # directory only root may enter, so a restart never lands mid-switch.
  restartState = "/run/macro-agent-restart";
  restartAgent = pkgs.writeShellScript "macro-agent-restart" ''
    set -eu
    exec 9>${restartState}/lock
    ${lib.getExe' pkgs.util-linux "flock"} -w 20 9
    exec ${lib.getExe' config.systemd.package "systemctl"} restart --no-block macro-agent.service
  '';
  # A sibling unit runs inspection as the agent with the same home and
  # privilege boundaries. It starts in systemd's mount namespace.
  inspectionSandbox = builtins.removeAttrs sandbox [ "RestartSec" ] // {
    Restart = "no";
    PrivateNetwork = true;
    RestrictNamespaces = true;
    WorkingDirectory = workspace;
    RuntimeMaxSec = 800;
  };
  inspectionProperties = lib.mapAttrsToList (
    name: value:
    "--property=${name}=${
      if builtins.isList value then
        lib.concatStringsSep " " value
      else if builtins.isBool value then
        lib.boolToString value
      else
        toString value
    }"
  ) inspectionSandbox;
  # The owner's view of who the agent knows (files/agent-people): the
  # harness runs it as macro through the fleet's exec, at
  # /run/current-system/sw/bin/macro-agent-people.
  peopleView = pkgs.writeShellApplication {
    name = "macro-agent-people";
    runtimeInputs = [ pkgs.coreutils ];
    text = ''
      bundles=${runtimeBundles}
      people=${workspace}/state/private/people
      bun=${lib.getExe bun}
    ''
    + builtins.readFile ./files/agent-people;
  };
  # The guest daemon's runtime transaction (`teammates_admin guest`,
  # `--runtime-transaction`): its paths and the agent's inspection sandbox.
  runtimeTransaction = json.generate "macro-agent-runtime-transaction.json" {
    agentUnit = "macro-agent.service";
    paths = {
      bundles = runtimeBundles;
      control = runtimeControl;
      restartLock = "${restartState}/lock";
      bundleOrigin = "/var/lib/macrod/runtime-bucket-url";
      imageSystem = "/run/current-system";
      agentCgroup = "/sys/fs/cgroup/macro.slice/${sandbox.Slice}/macro-agent.service";
      inherit workspace lastGood bootHead;
    };
    restartMarker = restartFile;
    inspection = {
      properties = inspectionProperties;
      path = lib.makeBinPath [
        pkgs.bash
        pkgs.coreutils
        pkgs.git
        pkgs.util-linux
      ];
      env = "${pkgs.coreutils}/bin/env";
    };
  };
  # The guest daemon's agent environment (`--agent-environment`): the files
  # `agent.deliver` writes and `agent.remove` deletes, their owner, and where
  # the first delivery of a boot leaves its trace for start-agent.
  agentEnvironmentFiles = json.generate "macro-agent-environment.json" {
    agentUnit = "macro-agent.service";
    environment = agentEnvironment;
    browserNetwork = browserNetworkCredential;
    user = user.uid;
    group = config.users.groups.${user.group}.gid;
    setupTraceparent = setupTraceparent;
  };
  # The guest daemon's view of the agent's home (`--agent-home`): the drive
  # files `screen.*` write, the marks `clipboard.check` reads, and the
  # rebuild `home.rebuild` runs again. Paths below `home` are relative: the
  # daemon opens them through no symlink, as the agent can write them.
  agentHomeFiles = json.generate "macro-agent-home.json" {
    inherit home;
    state = lib.removePrefix "${home}/" state;
    clipboardMarks = "shared/clipboard-secrets";
    homeStatus = ".local/state/macro-home/status";
    displayGate = screenState;
    homeRebuildUnit = "macro-home-rebuild.service";
    user = user.uid;
    group = config.users.groups.${user.group}.gid;
  };
  waitForDisplay = pkgs.writeShellScript "wait-for-agent-display" ''
    until [ -S /tmp/.X11-unix/X${toString displayNumber} ]; do sleep 0.2; done
  '';
in
{
  options.macro.box.agent = {
    computerUse = {
      package = lib.mkOption {
        type = lib.types.package;
        default = import ./_computer-use-linux.nix { inherit pkgs; };
        description = "computer-use-linux, built from source at a pinned release.";
      };
    };
    lastGood = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = lastGood;
      description = "Where the runtime writes its HEAD once a boot is healthy (MUPPET_LAST_GOOD_FILE).";
    };
    mcpServers = lib.mkOption {
      type = lib.types.attrsOf json.type;
      readOnly = true;
      default = mcpServers;
      description = "The stdio MCP servers the runtime gives every wake (MUPPET_MCP_SERVERS_JSON).";
    };
    guest = {
      package = lib.mkOption {
        type = lib.types.package;
        description = "teammates_admin, built without `mail` (`.#macro-box-teammate-guest`).";
      };
      stateDirectory = lib.mkOption {
        type = lib.types.str;
        readOnly = true;
        default = guestState;
        description = "Where the daemon keeps its credential: root's, masked from the agent.";
      };
    };
  };

  # Only an agent teammate's computer runs it.
  config = lib.mkIf config.macro.box.agentMode {
    environment.systemPackages = [
      cfg.computerUse.package
      peopleView
      # The harness reaches the agent's screen (Xvnc on 5901) with
      # `socat STDIO TCP:127.0.0.1:5901` over the fleet's exec, whose PATH is
      # the system profile.
      pkgs.socat
    ]
    # The agent desktop's apps, on the system profile so a shell starts them.
    ++ map (app: app.package) desktopApps;
    users.groups.${agentGroup} = { };
    users.groups.${gateUser} = { };
    users.users.${gateUser} = {
      isSystemUser = true;
      group = gateUser;
    };
    # macro's own desktop and browser are for macro's sessions, not the
    # agent (its group), whose sandbox they would let it out of. Nor are its
    # own display's VNC (the harness's way in), X port (only the display
    # gate reaches it) and browser's DevTools port (only the DevTools gate
    # reaches it): any would let it act past a gate.
    networking.firewall.extraCommands =
      lib.concatMapStrings
        (iptables: ''
          ${iptables} -w -N macro-agent-out 2>/dev/null || ${iptables} -w -F macro-agent-out
          ${iptables} -w -A macro-agent-out -p tcp -m multiport --dports 5900,${toString vncPort},${toString xvncPort},9222,${toString browserDevtoolsPort} -m owner --gid-owner ${agentGroup} -j REJECT --reject-with tcp-reset
          ${iptables} -w -C OUTPUT -o lo -j macro-agent-out 2>/dev/null || ${iptables} -w -I OUTPUT -o lo -j macro-agent-out
        '')
        [
          "iptables"
          "ip6tables"
        ];
    networking.firewall.extraStopCommands =
      lib.concatMapStrings
        (iptables: ''
          ${iptables} -w -D OUTPUT -o lo -j macro-agent-out 2>/dev/null || true
        '')
        [
          "iptables"
          "ip6tables"
        ];
    fonts.packages = [
      pkgs.noto-fonts-cjk-sans
      pkgs.noto-fonts-color-emoji
    ];

    systemd.tmpfiles.settings."20-macro-agent" = {
      ${home}.d = {
        user = "macro";
        group = "macro";
        mode = "0700";
      };
      ${runtimeBundles}.d = {
        user = "root";
        group = "root";
        mode = "0755";
      };
      ${runtimeControl}.d = {
        user = "root";
        group = "root";
        mode = "0755";
      };
      "${runtimeControl}/receipts".d = {
        user = "macro";
        group = agentGroup;
        mode = "0700";
      };
      ${restartState}.d = {
        user = "root";
        group = "root";
        mode = "0700";
      };
      ${setupTraceDirectory}.d = {
        user = "root";
        group = "root";
        mode = "0755";
      };
      # The guest daemon writes the driver file (macro's); the gate reads it.
      ${screenState}.d = {
        user = "macro";
        group = gateUser;
        mode = "0750";
      };
      ${desktopRuntime}.d = {
        user = "macro";
        group = agentGroup;
        mode = "0700";
      };
      ${browserNetPrivate}.d = {
        user = browserNetUser;
        group = browserNetUser;
        mode = "0700";
      };
      ${browserNetPublic}.d = {
        user = browserNetUser;
        group = browserNetUser;
        mode = "0755";
      };
      ${browserProfile}.d = {
        user = "macro";
        group = "macro";
        mode = "0700";
      };
      ${state}.d = {
        user = "macro";
        group = "macro";
        mode = "0700";
      };
    };

    systemd.targets.macro-agent = {
      description = "This computer runs an agent teammate";
      wantedBy = lib.optionals (config.macro.box.role == "agent") [ "multi-user.target" ];
    };

    # After the daemon's `ExecStartPre` (`guest recover-runtime`), which
    # restores or resets the selection the agent starts on; wanted, not
    # required, so a restart of the daemon leaves the agent running.
    systemd.services.macro-agent = agentUnit // {
      description = "Macro agent teammate";
      wants = agentUnit.wants ++ [
        "teammate-guest.service"
        "macro-home-activate.service"
      ];
      after = agentUnit.after ++ [
        "teammate-guest.service"
        "macro-home-activate.service"
      ];
      wantedBy = [ "multi-user.target" ];
      serviceConfig = hardening // {
        WorkingDirectory = home;
        ExecStart = "${lib.getExe startAgent} run";
        ExecStopPost = lib.getExe agentStopped;
        # Code that needs a newer image (start-agent's 79) can't start on this
        # one, and has nothing to roll back to: no retrying. It starts again
        # when the computer boots a newer image.
        RestartPreventExitStatus = 79;
        # A call is a child process; a restart must not hang up on anyone.
        KillMode = "process";
      };
    };

    # The teammate guest daemon: root, as its later commands install the
    # agent's credentials and runtime, confined by its unit instead
    # (`docs/design/teammates-control-plane.md`, "Privileges"). It serves no
    # local socket.
    # Its state directory, which its sandbox binds and so must exist before
    # it starts; an ExecStartPre=+ can't make it (the unit's namespace is set
    # up first, and fails on the missing bind).
    systemd.services.teammate-guest-state = {
      description = "Make the teammate guest daemon's state directory";
      unitConfig.RequiresMountsFor = "/home";
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = "${pkgs.coreutils}/bin/install -d -m 0700 -o root -g root ${guestState}";
      };
    };
    systemd.services.teammate-guest = {
      description = "Teammate guest daemon: this computer's socket to the harness";
      wantedBy = [ "macro-agent.target" ];
      wants = [ "network-online.target" ];
      requires = [ "teammate-guest-state.service" ];
      after = [
        "network-online.target"
        "teammate-guest-state.service"
        "systemd-tmpfiles-setup.service"
      ];
      unitConfig = {
        RequiresMountsFor = "/home";
        StartLimitIntervalSec = 0;
      };
      # The runtime transaction drives systemd with `systemctl` and runs the
      # agent's view in `systemd-run` units.
      path = [ config.systemd.package ];
      serviceConfig = {
        # Only on an agent's computer, even when started by hand: the host's
        # enrollment restart names macrod's units, and a person's computer
        # has these units too.
        ExecCondition = config.macro.box.roleIs.agent;
        # At boot, before the agent's first start, the selection a changed
        # image retired is reset and an interrupted runtime transaction's is
        # restored. A daemon restart leaves the transaction to `serve`, which
        # restarts the agent once this unit has started (the agent's unit is
        # ordered after it). A failure never keeps the daemon down: the next
        # transaction reconciles first.
        ExecStartPre = "-${
          lib.escapeShellArgs [
            (lib.getExe cfg.guest.package)
            "guest"
            "recover-runtime"
            "--state"
            guestState
            "--runtime-transaction"
            runtimeTransaction
          ]
        }";
        # The boot recovery restarts nothing, but writes the schedule replay
        # and prunes bundles.
        TimeoutStartSec = 120;
        ExecStart = lib.escapeShellArgs [
          (lib.getExe cfg.guest.package)
          "guest"
          "serve"
          "--from"
          config.macro.box.enrollFrom
          "--state"
          guestState
          "--runtime-transaction"
          runtimeTransaction
          "--agent-environment"
          agentEnvironmentFiles
          "--agent-home"
          agentHomeFiles
        ];
        Restart = "always";
        RestartSec = 2;
        RestartSteps = 5;
        RestartMaxDelaySec = 60;
        UMask = "0077";
        ProtectSystem = "strict";
        ProtectHome = "tmpfs";
        BindPaths = [
          guestState
          # The runtime transaction's bundles, selection, journal and lock.
          runtimeBundles
          # agent.env and browser-network.env (agent.deliver), beside the
          # runtime bucket's origin: /var/lib/macrod, or on the data disk
          # where it links (which ProtectHome would hide).
          config.macro.box.macrodStateDirectory
          # The agent's home: its drive files, clipboard marks and Home
          # Manager status. The whole home, which the agent can't replace,
          # rather than a directory in it, which it could swap for a symlink
          # before the bind is made; the daemon opens what is below it
          # through no symlink.
          "-${home}"
        ];
        # Its fence and the inspection's git metadata, the restart lock, the
        # setup trace it leaves for start-agent, and the display gate's
        # driver file (screen.*).
        ReadWritePaths = [
          runtimeControl
          restartState
          setupTraceDirectory
          screenState
        ];
        CapabilityBoundingSet = [
          "CAP_CHOWN"
          "CAP_DAC_OVERRIDE"
          "CAP_FOWNER"
          "CAP_SETUID"
          "CAP_SETGID"
          "CAP_KILL"
        ];
        NoNewPrivileges = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectKernelLogs = true;
        ProtectControlGroups = true;
        ProtectClock = true;
        ProtectHostname = true;
        RestrictSUIDSGID = true;
        RestrictRealtime = true;
        RestrictNamespaces = true;
        LockPersonality = true;
        SystemCallArchitectures = "native";
        RestrictAddressFamilies = [
          "AF_UNIX"
          "AF_INET"
          "AF_INET6"
        ];
        # Resumes jump the clock.
        WatchdogSec = 0;
      };
    };

    # The teammate's Home Manager generation, activated again once per boot
    # when its store paths survived (`files/home-activate`); never fails the
    # agent's start.
    systemd.services.macro-home-activate = {
      description = "Activate the agent teammate's Home Manager generation";
      wantedBy = [ "macro-agent.target" ];
      unitConfig.RequiresMountsFor = "/home";
      path = [
        config.nix.package
        pkgs.coreutils
      ];
      environment.HOME = home;
      serviceConfig = sandbox // {
        Type = "oneshot";
        RemainAfterExit = true;
        Restart = "no";
        TimeoutStartSec = 120;
        ExecStart = pkgs.writeShellScript "home-activate" (builtins.readFile ./files/home-activate);
      };
    };
    # After an image update, the teammate's Home Manager configuration
    # switched to again on this image (`files/home-rebuild`), beside the
    # agent's start rather than before it: it downloads.
    systemd.services.macro-home-rebuild = {
      description = "Rebuild the agent teammate's Home Manager generation after an image update";
      wantedBy = [ "macro-agent.target" ];
      wants = [ "network-online.target" ];
      after = [
        "network-online.target"
        "macro-home-activate.service"
      ];
      unitConfig.RequiresMountsFor = "/home";
      path = [
        config.macro.box.home.cli
        config.nix.package
        pkgs.git
        pkgs.coreutils
        pkgs.util-linux
      ];
      environment = {
        HOME = home;
        AGENT_WORKSPACE = workspace;
      };
      serviceConfig = sandbox // {
        Type = "oneshot";
        RemainAfterExit = true;
        Restart = "no";
        TimeoutStartSec = 1800;
        ExecStart = pkgs.writeShellScript "home-rebuild" (builtins.readFile ./files/home-rebuild);
      };
    };

    # A new, rewritten or removed agent environment, or the runtime's restart
    # marker after a land, restarts the agent (a removed file fails its
    # condition, so it stays stopped).
    systemd.paths.macro-agent = {
      description = "Watch the agent environment and its restart marker";
      wantedBy = [ "multi-user.target" ];
      pathConfig = {
        PathChanged = [
          agentEnvironment
          restartFile
        ];
        Unit = "macro-agent-restart.service";
      };
    };
    systemd.services.macro-agent-restart = {
      description = "Restart the agent teammate";
      serviceConfig = {
        Type = "oneshot";
        # Not during a runtime transaction's switch: after it.
        ExecStart = restartAgent;
      };
    };

    # The agent's own desktop for computer use, beside macro's :0. Xvnc
    # listens for X on TCP only (no socket, no abstract one), with no X
    # access control of its own (`-ac`): the firewall keeps the port off the
    # network and off the agent's group, and the gate below is the agent's
    # way to it.
    systemd.targets.macro-agent-desktop = {
      description = "The agent teammate's desktop";
      wants = desktopUnits;
      wantedBy = [ "multi-user.target" ];
    };
    systemd.services.macro-agent-display = desktopService displayDescription {
      ExecStart = "${pkgs.tigervnc}/bin/Xvnc :${toString xvncDisplayNumber} -geometry 1920x1080 -depth 24 -rfbport ${toString vncPort} -interface 127.0.0.1 -localhost -SecurityTypes None -UseBlacklist 0 -AlwaysShared -SendPrimary=0 -listen tcp -nolisten unix -nolisten local -ac";
    } { };
    # The agent's display socket (:1 in its /tmp): every X client of the
    # agent goes through it, and while a person drives (`${screenState}/driver`)
    # it turns the requests that make input into no-ops
    # (`files/macro-agent-xgate.py`). Its own user, outside the agent's group:
    # the agent can't stop, trace or bypass it.
    systemd.services.macro-agent-xgate = {
      description = "Gate on the agent teammate's display (${display} to Xvnc :${toString xvncDisplayNumber})";
      bindsTo = [ "macro-agent-display.service" ];
      after = [ "macro-agent-display.service" ];
      unitConfig = {
        StartLimitIntervalSec = 0;
        JoinsNamespaceOf = "macro-agent-display.service";
      };
      serviceConfig = {
        User = gateUser;
        Group = gateUser;
        ExecStart = lib.escapeShellArgs [
          (lib.getExe pkgs.python3)
          "-I"
          "${gates}/macro-agent-xgate.py"
          "--listen"
          "/tmp/.X11-unix/X${toString displayNumber}"
          "--upstream"
          "127.0.0.1:${toString xvncPort}"
          "--driver"
          "${screenState}/driver"
        ];
        Restart = "always";
        RestartSec = 1;
        # Xvnc may still be starting: the first connect is retried.
        PrivateTmp = true;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [
          "AF_UNIX"
          "AF_INET"
        ];
      };
    };
    # The agent's browser DevTools (${browserCdpUrl}): relays to Chromium on
    # ${toString browserDevtoolsPort} and, while a person drives, answers DevTools
    # input calls with an error instead of passing them
    # (`files/macro-agent-cdpgate.py`). The display gate's user, outside the
    # agent's group.
    systemd.services.macro-agent-cdpgate = {
      description = "Gate on the agent teammate's browser DevTools (${toString cdpPort} to ${toString browserDevtoolsPort})";
      unitConfig.StartLimitIntervalSec = 0;
      serviceConfig = {
        User = gateUser;
        Group = gateUser;
        ExecStart = lib.escapeShellArgs [
          (lib.getExe pkgs.python3)
          "-I"
          "${gates}/macro-agent-cdpgate.py"
          "--listen"
          "127.0.0.1:${toString cdpPort}"
          "--upstream"
          "127.0.0.1:${toString browserDevtoolsPort}"
          "--driver"
          "${screenState}/driver"
        ];
        Restart = "always";
        RestartSec = 1;
        PrivateTmp = true;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [ "AF_INET" ];
      };
    };
    # Whatever its menu starts stays in the sandbox.
    systemd.services.macro-agent-openbox = lib.recursiveUpdate (desktopService
      "Openbox on the agent teammate's display"
      {
        ExecStartPre = waitForDisplay;
        ExecStart = lib.getExe' pkgs.openbox "openbox";
      }
      afterDisplay
    ) { environment.XDG_CONFIG_DIRS = "${openboxMenu}:${pkgs.openbox}/etc/xdg:/etc/xdg"; };
    systemd.services.macro-agent-bus = desktopService "The agent teammate's session bus, with AT-SPI" {
      ExecStart = "${lib.getExe' pkgs.dbus "dbus-daemon"} --nofork --nopidfile --config-file=${busConfig}";
    } afterDisplay;
    systemd.services.macro-agent-sound =
      desktopService "The agent teammate's sound server"
        {
          ExecStart = "${lib.getExe' pkgs.pulseaudio "pulseaudio"} --daemonize=no --exit-idle-time=-1 --log-target=stderr -n --file=${soundConfig}";
        }
        {
          environment = desktopEnvironment // {
            HOME = home;
            PULSE_RUNTIME_PATH = "${desktopRuntime}/pulse";
          };
        };
    # The agent's browser, on its desktop (so a screen share shows it), with
    # DevTools on loopback only and AT-SPI on for computer use. It always
    # starts: on what the browser network published, or directly.
    systemd.services.macro-agent-browser =
      desktopService "Agent teammate's Chromium on ${display}, DevTools on ${browserCdpUrl}"
        {
          ExecStartPre = [
            waitForDisplay
            # As root, outside the sandbox: a snapshot of what the browser
            # network published, which the launcher follows.
            "+${lib.getExe checkBrowserNetwork} ${agentEnvironment} ${browserNetworkPublished} ${browserNetUser} ${browserNetworkApplied}"
          ];
          ExecStart = lib.concatStringsSep " " [
            (lib.getExe startBrowser)
            browserNetworkApplied
            (toString browserForwarderPort)
            (lib.getExe pkgs.chromium)
            "--user-data-dir=${browserProfile}"
            "--remote-debugging-address=127.0.0.1"
            "--remote-debugging-port=${toString browserDevtoolsPort}"
            "--force-renderer-accessibility"
            "--no-first-run"
            "--no-default-browser-check"
            "--disable-dev-shm-usage"
            "--password-store=basic"
            "--start-maximized"
          ];
        }
        {
          bindsTo = [ "macro-agent-display.service" ];
          after = [
            "macro-agent-display.service"
            "macro-agent-openbox.service"
            "macro-agent-bus.service"
            "macro-agent-sound.service"
            # Ready once its first read is acted on.
            "macro-agent-browser-net.service"
          ];
          wants = [
            "macro-agent-cdpgate.service"
            "macro-agent-bus.service"
            "macro-agent-sound.service"
            "macro-agent-browser-net.service"
            "macro-agent-browser-switch.service"
          ];
        };
    users.users.${browserNetUser} = {
      isSystemUser = true;
      group = browserNetUser;
    };
    users.groups.${browserNetUser} = { };
    # The browser network: the agent's residential lease, its proxy's
    # credentials and gost, as browserNetUser (files/agent-browser-net),
    # with the agent's key from agent.env. It publishes only what the
    # browser starts with; the published file goes when it stops, so a
    # browser started meanwhile browses directly.
    systemd.services.macro-agent-browser-net = {
      description = "Agent teammate's browser network: its residential lease and forwarder";
      wantedBy = [ "multi-user.target" ];
      after = [
        "network-online.target"
        "systemd-tmpfiles-setup.service"
      ];
      wants = [ "network-online.target" ];
      # Production rhythm; the VM test shortens it.
      environment = {
        RESIDENTIAL_SECONDS = "300";
        DIRECT_SECONDS = "60";
        # Macro releases an unrenewed lease after 15 minutes.
        LEASE_EXPIRY_SECONDS = "600";
        # How long a proxy that failed stays unused before it is tried again.
        RESIDENTIAL_RETRY_SECONDS = "600";
        FETCH_BACKOFF_SECONDS = "600";
        POLL_SECONDS = "5";
      };
      unitConfig = {
        ConditionPathExists = [
          agentEnvironment
          browserNetworkCredential
        ];
        StartLimitIntervalSec = 0;
      };
      serviceConfig = {
        Type = "notify";
        NotifyAccess = "all";
        # Its first read and probe; past this the browser starts directly.
        TimeoutStartSec = 150;
        User = browserNetUser;
        Group = browserNetUser;
        UMask = "0077";
        LoadCredential = "browser-network.env:${browserNetworkCredential}";
        ExecStart = lib.concatStringsSep " " [
          (lib.getExe browserNet)
          "%d/browser-network.env"
          browserNetPrivate
          browserNetworkPublished
          browserNetworkApplied
          browserForwarderSocket
          (toString browserForwarderPort)
        ];
        ExecStopPost = "${lib.getExe' pkgs.coreutils "rm"} -f ${browserNetworkPublished}";
        Restart = "always";
        RestartSec = 5;
        # 78: agent.env lacks what it needs; only a new one helps.
        RestartPreventExitStatus = 78;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        ReadWritePaths = [
          browserNetPrivate
          browserNetPublic
        ];
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectKernelLogs = true;
        ProtectControlGroups = true;
        ProtectClock = true;
        ProtectHostname = true;
        ProtectProc = "invisible";
        RestrictSUIDSGID = true;
        RestrictRealtime = true;
        RestrictNamespaces = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
        RestrictAddressFamilies = [
          "AF_UNIX"
          "AF_INET"
          "AF_INET6"
        ];
      };
    };
    # Chromium's way to gost: 127.0.0.1:18118, bound by systemd from boot
    # until shutdown whether or not gost runs, relayed to gost's unix socket
    # by systemd-socket-proxyd as browserNetUser, with no network of its own.
    # While gost is down a connection fails; the agent can't listen there
    # in its place, nor reach gost's socket.
    systemd.sockets.macro-agent-browser-forwarder = {
      description = "The agent teammate's browser forwarder on 127.0.0.1:${toString browserForwarderPort}";
      wantedBy = [ "sockets.target" ];
      listenStreams = [ "127.0.0.1:${toString browserForwarderPort}" ];
    };
    systemd.services.macro-agent-browser-forwarder = {
      description = "Relay the agent teammate's browser to its forwarder";
      requires = [ "macro-agent-browser-forwarder.socket" ];
      after = [ "macro-agent-browser-forwarder.socket" ];
      serviceConfig = {
        ExecStart = "${config.systemd.package}/lib/systemd/systemd-socket-proxyd ${browserForwarderSocket}";
        User = browserNetUser;
        Group = browserNetUser;
        PrivateNetwork = true;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectProc = "invisible";
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [
          "AF_UNIX"
          "AF_INET"
        ];
      };
    };
    # The switcher (files/agent-browser-switch), in the agent's sandbox:
    # restarts the browser, through root, when what it runs on differs from
    # what the browser network published.
    systemd.services.macro-agent-browser-switch = {
      description = "Restart the agent teammate's browser on its browser network";
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-tmpfiles-setup.service" ];
      environment = {
        BUSY_POLL_SECONDS = "10";
        BUSY_STALE_SECONDS = "120";
        BUSY_LIMIT_SECONDS = "1800";
        BUSY_DIRECT_LIMIT_SECONDS = "300";
        SWITCH_WAIT_SECONDS = "120";
      };
      unitConfig = {
        ConditionPathExists = agentEnvironment;
        StartLimitIntervalSec = 0;
      };
      serviceConfig = sandbox // {
        ExecStart = lib.concatStringsSep " " [
          (lib.getExe switchBrowser)
          browserNetworkPublished
          browserNetworkApplied
          browserBusy
          browserNetworkSwitch
        ];
        RestartSec = 5;
      };
    };
    # The switcher's request restarts the browser. PathChanged, so root
    # never has to remove what the agent wrote, and reads nothing from it.
    systemd.paths.macro-agent-browser-switch = {
      description = "Watch for the agent teammate's browser switcher asking for a restart";
      wantedBy = [ "multi-user.target" ];
      pathConfig = {
        PathChanged = browserNetworkSwitch;
        Unit = "macro-agent-browser-restart.service";
      };
    };
    systemd.services.macro-agent-browser-restart = {
      description = "Restart the agent teammate's browser on its browser network";
      unitConfig.StartLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        ExecStart = "${config.systemd.package}/bin/systemctl restart macro-agent-browser.service";
        Restart = "on-failure";
        RestartSec = 60;
      };
    };
    # A new, rewritten or removed agent environment restarts the browser
    # network, the switcher and the browser on it; without an agent the
    # browser network's files go, so the browser runs plain.
    systemd.paths.macro-agent-browser-network = {
      description = "Watch the agent environment for the browser network";
      wantedBy = [ "multi-user.target" ];
      pathConfig = {
        PathChanged = [
          agentEnvironment
          browserNetworkCredential
        ];
        Unit = "macro-agent-browser-network-restart.service";
      };
    };
    systemd.services.macro-agent-browser-network-restart = {
      description = "Apply the agent teammate's browser network";
      unitConfig.StartLimitIntervalSec = 0;
      serviceConfig = {
        Type = "oneshot";
        ExecStart = lib.concatStringsSep " " [
          (lib.getExe applyBrowserNetwork)
          agentEnvironment
          browserNetPrivate
          browserNetworkPublished
        ];
        # A restart that fails (its credential, say) is tried again; the VM
        # test shortens the pace.
        Restart = "on-failure";
        RestartSec = 60;
      };
    };
  };
}
