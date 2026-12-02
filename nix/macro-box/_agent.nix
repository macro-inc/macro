# The agent teammate (packages/starter-agent on @macro-inc/teammate and packages/muppet): one agent
# per computer. `macrod enroll` writes the agent's environment to
# `agentEnvironment` when the enrollment carries an agent and rewrites it on
# re-enrollment; without an agent the file is absent and nothing runs.
#
# It runs as macro, the user harnessd keeps Claude's sign-in for, but in a
# hardened system unit: its own home under ~macro/agent and nothing else of
# /home, no privilege gain (so no sudo), no capabilities. agent.env reaches
# it as a systemd credential, never as process environment.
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
  # HOME for the agent: its Claude Code settings and git config are its own.
  home = "${user.home}/agent";
  workspace = "${home}/workspace";
  state = "${home}/state";
  lastGood = "${state}/last-good";
  failures = "${state}/failed-boots";
  bootHead = "${state}/boot-head";
  restartFile = "${home}/.restart";
  # The volume is mounted at /home. This directory is outside the
  # unprivileged user's home so the image can trust a selection after reboot.
  runtimeBundles = "/home/.macro-agent-runtime";
  runtimeControl = "/run/macro-agent-runtime";
  # The agent's browser profile: its logins survive restarts and image
  # updates on the data disk.
  browserProfile = "${home}/browser";
  # 9222 is macro's Chromium on :0.
  cdpPort = 9223;
  browserCdpUrl = "http://127.0.0.1:${toString cdpPort}";
  # The agent's desktop (its bus, AT-SPI and sound) runs outside macro's
  # user session, which would let it out of its sandbox: its sockets live
  # here, and nothing of /run/user/${uid} is in its view.
  desktopRuntime = "/run/macro-agent";
  busAddress = "unix:path=${desktopRuntime}/bus";
  pulseServer = "unix:${desktopRuntime}/pulse/native";
  # Every process of the agent and its desktop has this primary group, and
  # the firewall keeps it off macro's own desktop and browser.
  agentGroup = "macro-agent";
  # harnessd's Claude sign-in (`credential.json`), which the `claude`
  # wrapper reads.
  claudeSignIn = "${config.macro.box.harnessd.stateDirectory}/claude";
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

  # nixpkgs' Bun 1.3.13 times out in Playwright's connectOverCDP, which the
  # agent's browser capability and its checks use; 1.4.2 connects. Drop this
  # once nixpkgs ships >= 1.4.2.
  bun =
    assert lib.assertMsg (lib.versionOlder pkgs.bun.version "1.4.2")
      "nixpkgs ships Bun ${pkgs.bun.version}; drop the agent's Bun override";
    pkgs.bun.overrideAttrs {
      version = "1.4.2";
      src = pkgs.fetchurl {
        url = "https://github.com/oven-sh/bun/releases/download/bun-v1.4.2/bun-linux-x64.zip";
        hash = "sha256-NjaPrvdSeHXV/6UuU81IAhdB8qg+tiCKjdZAaNQiqRM=";
      };
    };

  ffmpegX11grab = pkgs.runCommand "ffmpeg-x11grab" { } ''
    mkdir -p $out/bin
    ln -s ${pkgs.ffmpeg-full}/bin/ffmpeg $out/bin/ffmpeg-x11grab
  '';
  # What the runtime runs by name (calls share :1 through ffmpeg-x11grab and
  # record the default sink with parec). `claude` comes
  # from the system profile, where the image installs the wrapper that reads
  # harnessd's sign-in.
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
    # For the runtime to run capability scripts and Claude's tools with the
    # credentials directory masked (`bwrap --tmpfs /run/credentials`).
    pkgs.bubblewrap
    # solveCaptcha's one bounded solver run (Kimi through the harness).
    pkgs.opencode
  ];
  scriptVariables = ''
    workspace=${workspace}
    last_good=${lastGood}
    failures=${failures}
    boot_head=${bootHead}
    max_failed_boots=3
    runtime=${cfg.runtime}
    runtime_bundles=${runtimeBundles}
    runtime_control=${runtimeControl}
    helper=${lib.getExe credentialHelper}
    helper_credentials=/run/credentials/macro-agent.service/agent.env
    setup_traceparent=/run/macrod/agent-traceparent
    setup_traceparent_used=${state}/setup-traceparent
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

  # Stdio MCP servers the runtime adds to its Claude Code query.
  mcpServers = {
    computer-use-linux = {
      type = "stdio";
      command = lib.getExe cfg.computerUse.package;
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
    # Bound read-only below; the runtime binds it into Claude's sandbox.
    HARNESSD_STATE_DIRECTORY = claudeSignIn;
    MUPPET_MCP_SERVERS_JSON = builtins.toJSON mcpServers;
    # The agent's Chromium on its desktop, for muppet's browser utility.
    MUPPET_BROWSER_CDP_URL = browserCdpUrl;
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
    # macro's group may enter it, and the agent runs in that group too; the
    # directory outlives the socket, so a recreated socket stays hidden.
    # No "-": the agent doesn't start rather than start without the mask.
    InaccessiblePaths = [
      pauseState
      screenState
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
    # The token `claude` reads.
    BindReadOnlyPaths = [
      claudeSignIn
      runtimeBundles
    ];
    ReadWritePaths = sandbox.ReadWritePaths ++ [ "${runtimeControl}/receipts" ];
    MemoryMax = "75%";
    TasksMax = 4096;
    LoadCredential = "agent.env:${agentEnvironment}";
    RestartSec = 5;
    RestartSteps = 5;
    RestartMaxDelaySec = 60;
  };
  agentUnit = {
    wants = [
      "network-online.target"
      "macrod-enroll.service"
    ]
    ++ desktopUnits;
    after = [
      "network-online.target"
      "macrod-enroll.service"
    ]
    ++ desktopUnits;
    path = runtimePath ++ [
      "/run/wrappers"
      "/run/current-system/sw"
    ];
    inherit environment;
    unitConfig = {
      ConditionPathExists = agentEnvironment;
      StartLimitIntervalSec = 0;
      JoinsNamespaceOf = "macro-agent-display.service";
    };
  };

  desktopUnits = [
    "macro-agent-display.service"
    "macro-agent-xgate.service"
    "macro-agent-openbox.service"
    "macro-agent-bus.service"
    "macro-agent-sound.service"
    "macro-agent-browser.service"
  ];
  # A unit of the agent's desktop; all but the display join its /tmp.
  desktopService =
    description: service: extra:
    {
      inherit description;
      wantedBy = [ "multi-user.target" ];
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
  # Freezes or thaws the agent's unit for a person's take-over of its
  # screen (files/macro-agent-pause): one request per connection to
  # pauseSocket, in a directory only root and macro's group may enter, which
  # the sandbox hides whole (the agent is in macro's group too). Each freeze
  # arms a dead-man timer the harness keeps re-arming; a restart asked for
  # while frozen waits for the thaw.
  pauseState = "/run/macro-agent-pause";
  pauseSocket = "${pauseState}/sock";
  systemctl = lib.getExe' config.systemd.package "systemctl";
  pauseAgent = pkgs.writeShellApplication {
    name = "macro-agent-pause";
    runtimeInputs = [
      config.systemd.package
      pkgs.coreutils
      pkgs.util-linux
    ];
    text = builtins.readFile ./files/macro-agent-pause;
  };
  # Through the helper, under its lock: a restart asked for while the agent
  # is frozen runs at the thaw.
  restartAgent = pkgs.writeShellScript "macro-agent-restart" ''
    exec ${lib.getExe pauseAgent} restart -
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
  runtimeUpdate = pkgs.writeShellApplication {
    name = "macro-agent-runtime-update";
    runtimeInputs = [
      config.systemd.package
      pkgs.bash
      pkgs.coreutils
      pkgs.curl
      pkgs.findutils
      pkgs.git
      pkgs.jq
      pkgs.python3
      pkgs.util-linux
      pkgs.zstd
    ];
    text = ''
      self=$0
      image_system=/run/current-system
      file_helper=${./files/agent-runtime-files.py}
      workspace=${workspace}
      last_good=${lastGood}
      boot_head=${bootHead}
      restart_marker=${restartFile}
      bundles=${runtimeBundles}
      control=${runtimeControl}
      pause=${pauseState}
      image_runtime=${cfg.runtime}
      agent_cgroup=/sys/fs/cgroup/macro.slice/${sandbox.Slice}/macro-agent.service
      inspection_properties=( ${lib.escapeShellArgs inspectionProperties} )
    ''
    + builtins.readFile ./files/agent-runtime-update;
  };
  waitForDisplay = pkgs.writeShellScript "wait-for-agent-display" ''
    until [ -S /tmp/.X11-unix/X${toString displayNumber} ]; do sleep 0.2; done
  '';
in
{
  options.macro.box.agent = {
    runtime = lib.mkOption {
      type = lib.types.package;
      default = import ./_agent-runtime.nix { inherit pkgs; };
      description = "node_modules for the starter agent, with @macro-inc/muppet and @macro-inc/sdk.";
    };
    computerUse = {
      package = lib.mkOption {
        type = lib.types.package;
        default = import ./_computer-use-linux.nix { inherit pkgs; };
        description = "computer-use-linux, built from source at a pinned release.";
      };
    };
    mcpServers = lib.mkOption {
      type = lib.types.attrsOf json.type;
      readOnly = true;
      default = mcpServers;
      description = "The stdio MCP servers the runtime adds to its Claude Code query (MUPPET_MCP_SERVERS_JSON).";
    };
  };

  # Only an agent teammate's computer runs it.
  config = lib.mkIf config.macro.box.agentMode {
    environment.systemPackages = [
      cfg.computerUse.package
      runtimeUpdate
      # The harness reaches the agent's screen (Xvnc on 5901) with
      # `socat STDIO TCP:127.0.0.1:5901` over the fleet's exec, whose PATH is
      # the system profile.
      pkgs.socat
      # A native app for the agent's desktop: a small GTK text editor, which
      # the desktop tools drive through its accessibility tree. Its polkit
      # "open as root" action can't serve the agent (NoNewPrivileges, no
      # SUID), and its build has no switch to leave it out.
      pkgs.mousepad
    ];
    users.groups.${agentGroup} = { };
    users.groups.${gateUser} = { };
    users.users.${gateUser} = {
      isSystemUser = true;
      group = gateUser;
    };
    # macro's own desktop and browser are for macro's sessions, not the
    # agent (its group), whose sandbox they would let it out of. Nor are its
    # own display's VNC (the harness's way in) and X port (only the display
    # gate reaches it): either would let it act past the gate.
    networking.firewall.extraCommands =
      lib.concatMapStrings
        (iptables: ''
          ${iptables} -w -N macro-agent-out 2>/dev/null || ${iptables} -w -F macro-agent-out
          ${iptables} -w -A macro-agent-out -p tcp -m multiport --dports 5900,${toString vncPort},${toString xvncPort},9222 -m owner --gid-owner ${agentGroup} -j REJECT --reject-with tcp-reset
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
      ${pauseState}.d = {
        user = "root";
        group = "macro";
        mode = "0750";
      };
      # The harness (as macro) writes the driver file; the gate reads it.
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
      # Bound into the agent's unit, so it exists before the first sign-in.
      ${claudeSignIn}.d = {
        user = "macro";
        group = "macro";
        mode = "0700";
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
      # Claude Code's first-run screens never show in a service.
      "${home}/.claude.json" = {
        C.argument = toString (
          pkgs.writeText "agent-claude.json" (builtins.toJSON { hasCompletedOnboarding = true; })
        );
        Z = {
          user = "macro";
          group = "macro";
          mode = "0600";
        };
      };
    };

    systemd.services.macro-agent = agentUnit // {
      description = "Macro agent teammate";
      requires = (agentUnit.requires or [ ]) ++ [ "macro-agent-runtime-boot.service" ];
      after = agentUnit.after ++ [ "macro-agent-runtime-boot.service" ];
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

    systemd.services.macro-agent-runtime-boot = {
      description = "Restore the previous agent runtime after an interrupted update";
      unitConfig.RequiresMountsFor = "/home";
      after = [ "systemd-tmpfiles-setup.service" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = "${lib.getExe runtimeUpdate} boot";
      };
    };
    systemd.services.macro-agent-runtime-recover = {
      description = "Recover a failed agent runtime update";
      serviceConfig = {
        Type = "oneshot";
        TimeoutStartSec = 330;
        Restart = "on-failure";
        RestartSec = 2;
        ExecStart = "${lib.getExe runtimeUpdate} recover";
        ExecStopPost = "${lib.getExe runtimeUpdate} unfence";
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
        # Not while a person drives: then at the thaw.
        ExecStart = restartAgent;
      };
    };

    systemd.sockets.macro-agent-pause = {
      description = "Freeze or thaw the agent while a person drives its screen";
      wantedBy = [ "sockets.target" ];
      socketConfig = {
        ListenStream = pauseSocket;
        SocketUser = "root";
        SocketGroup = "macro";
        SocketMode = "0660";
        Accept = true;
        MaxConnections = 4;
      };
    };
    systemd.services."macro-agent-pause@" = {
      description = "Freeze or thaw the agent teammate";
      serviceConfig = {
        ExecStart = lib.getExe pauseAgent;
        StandardInput = "socket";
        StandardOutput = "socket";
        StandardError = "journal";
        RuntimeMaxSec = 30;
      };
    };

    # The agent's own desktop for computer use, beside macro's :0. Xvnc
    # listens for X on TCP only (no socket, no abstract one), with no X
    # access control of its own (`-ac`): the firewall keeps the port off the
    # network and off the agent's group, and the gate below is the agent's
    # way to it.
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
      wantedBy = [ "multi-user.target" ];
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
          # Its own store path, in the image's closure (a bare path would
          # name the whole flake source, which the image doesn't carry).
          "${./files/macro-agent-xgate.py}"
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
    # Whatever its menu starts stays in the sandbox.
    systemd.services.macro-agent-openbox = desktopService "Openbox on the agent teammate's display" {
      ExecStartPre = waitForDisplay;
      ExecStart = lib.getExe' pkgs.openbox "openbox";
    } afterDisplay;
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
    # DevTools on loopback only and AT-SPI on for computer use.
    systemd.services.macro-agent-browser =
      desktopService "Agent teammate's Chromium on ${display}, DevTools on ${browserCdpUrl}"
        {
          ExecStartPre = waitForDisplay;
          ExecStart = lib.concatStringsSep " " [
            (lib.getExe pkgs.chromium)
            "--user-data-dir=${browserProfile}"
            "--remote-debugging-address=127.0.0.1"
            "--remote-debugging-port=${toString cdpPort}"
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
          ];
          wants = [
            "macro-agent-bus.service"
            "macro-agent-sound.service"
          ];
        };
  };
}
