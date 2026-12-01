# The agent teammate's runtime closure, defined once for its two launchers:
# the hardened units on a Macro computer (`_agent.nix`) and the teammate
# runtime image on an owner's machine (`_teammate-image.nix`). `paths` says
# where a launcher keeps the agent's files and desktop sockets; everything
# else is the same, so a teammate behaves the same wherever it runs.
{
  pkgs,
  # node_modules for the runtime (`_agent-runtime.nix`).
  runtime,
  # computer-use-linux (`_computer-use-linux.nix`).
  computerUse,
  paths,
}:
let
  inherit (pkgs) lib;
  inherit (paths)
    workspace
    lastGood
    failures
    bootHead
    desktopRuntime
    displayNumber
    ;

  # 9222 is macro's Chromium on :0 of a Macro computer.
  cdpPort = 9223;
  browserCdpUrl = "http://127.0.0.1:${toString cdpPort}";
  display = ":${toString displayNumber}";
  vncPort = 5900 + displayNumber;
  busAddress = "unix:path=${desktopRuntime}/bus";
  pulseServer = "unix:${desktopRuntime}/pulse/native";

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
  # What the runtime runs by name (calls share the display through
  # ffmpeg-x11grab and record the default sink with parec). `claude` comes
  # from the launcher: the system profile on a Macro computer, the image's
  # PATH in the container.
  runtimePath = [
    bun
    pkgs.git
    pkgs.coreutils
    pkgs.chromium
    pkgs.pulseaudio
    pkgs.ffmpeg-headless
    ffmpegX11grab
    # Secrets put a value on the display's clipboard.
    pkgs.xclip
    # For the runtime to run capability scripts and Claude's tools with the
    # credentials directory masked (`bwrap --tmpfs`).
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
    runtime=${runtime}
    runtime_bundles=${paths.runtimeBundles}
    runtime_control=${paths.runtimeControl}
    helper=${lib.getExe credentialHelper}
    helper_credentials=${paths.helperCredentials}
    setup_traceparent=${paths.setupTraceparent}
    setup_traceparent_used=${paths.setupTraceparentUsed}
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

  # Stdio MCP servers the runtime adds to its Claude Code query.
  mcpServers = {
    computer-use-linux = {
      type = "stdio";
      command = lib.getExe computerUse;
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

  # The runtime's own environment, beside the desktop's; each launcher adds
  # where its credentials, restart marker and home are.
  environment = desktopEnvironment // {
    AGENT_SHELL = "1";
    AGENT_WORKSPACE = workspace;
    MUPPET_LAST_GOOD_FILE = lastGood;
    MUPPET_MCP_SERVERS_JSON = builtins.toJSON mcpServers;
    # The agent's Chromium on its desktop, for muppet's browser utility.
    MUPPET_BROWSER_CDP_URL = browserCdpUrl;
    LIVEKIT_FFMPEG_PATH = lib.getExe pkgs.ffmpeg-headless;
    # LiveKit's native modules link libstdc++.
    LD_LIBRARY_PATH = "${pkgs.stdenv.cc.cc.lib}/lib";
  };
in
{
  inherit
    bun
    runtimePath
    credentialHelper
    startAgent
    agentStopped
    accessibilitySettings
    desktopEnvironment
    environment
    mcpServers
    busConfig
    soundConfig
    display
    vncPort
    cdpPort
    browserCdpUrl
    ;
}
