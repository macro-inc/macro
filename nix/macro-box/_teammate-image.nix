# The teammate runtime image: the agent teammate's runtime closure
# (`_agent-closure.nix`, the same as a Macro computer's) as an OCI image for
# an owner's machine without a VM boundary, run by macrod with the flags in
# docs/design/teammate-runtime.md. uid 1000 `agent`, no capabilities, a
# read-only root; writable are only the agent volume (/teammate), tmpfs /tmp
# and /run/teammate-runtime. Built with the image release (its version is
# `version.json`'s) and published as a zstd `docker save` archive; macrod
# loads it only when its SHA-256 and id are the release's.
# `nix build .#teammate-runtime-image && ./result | docker load`.
{
  pkgs,
  runtime,
  computerUse,
  claudeCode,
}:
let
  inherit (pkgs) lib;
  uid = 1000;
  # The agent volume; a fresh named volume takes this directory's owner.
  volume = "/teammate";
  home = "${volume}/home";
  state = "${volume}/state";
  # Holds only the bind of agent.env, so bubblewrap hides it whole.
  credentials = "/run/teammate";
  # The runtime binds a launcher's Claude sign-in read-only into its
  # sandbox; an owner's machine has none (the brain and Claude Code go
  # through Macro's gateway with the agent's key), so it is an empty,
  # read-only directory of the image.
  noSignIn = "/etc/teammate/no-sign-in";
  # tmpfs: the desktop's sockets (bus, PulseAudio) and the runtime's
  # update fence and receipts.
  runtimeTmp = "/run/teammate-runtime";
  desktopRuntime = "${runtimeTmp}/desktop";

  closure = import ./_agent-closure.nix {
    inherit pkgs runtime computerUse;
    paths = {
      workspace = "${volume}/workspace";
      lastGood = "${state}/last-good";
      failures = "${state}/failed-boots";
      bootHead = "${state}/boot-head";
      runtimeBundles = "${volume}/runtime-bundles";
      runtimeControl = "${runtimeTmp}/control";
      helperCredentials = "${credentials}/agent.env";
      # macrod hands no setup trace to a container: these stay absent.
      setupTraceparent = "${runtimeTmp}/setup-traceparent";
      setupTraceparentUsed = "${state}/setup-traceparent";
      inherit desktopRuntime;
      displayNumber = 1;
    };
  };

  tools = pkgs.buildEnv {
    name = "teammate-runtime-tools";
    paths = closure.runtimePath ++ [
      claudeCode
      closure.startAgent
      closure.agentStopped
      closure.credentialHelper
      computerUse
      # What Claude Code's tools and capability scripts expect on PATH.
      pkgs.bashInteractive
      pkgs.findutils
      pkgs.gnugrep
      pkgs.gnused
      pkgs.gawk
      pkgs.diffutils
      pkgs.gnutar
      pkgs.gzip
      pkgs.which
      pkgs.procps
      pkgs.less
      pkgs.ripgrep
      pkgs.jq
      pkgs.curl
      # Enforced egress: macrod's holder runs `sleep`, its guard
      # `sh -c "nft -f - && nft -j list table inet macro_teammate"` in the
      # holder's network namespace; ip, capsh and ping are what the egress
      # test (files/teammate-egress-test) probes with.
      pkgs.nftables
      pkgs.iproute2
      pkgs.libcap
      pkgs.iputils
    ];
  };

  passwd = pkgs.writeTextDir "etc/passwd" ''
    root:x:0:0:root:/var/empty:/run/current-system/sw/bin/nologin
    agent:x:${toString uid}:${toString uid}:agent:${home}:${pkgs.bashInteractive}/bin/bash
  '';
  group = pkgs.writeTextDir "etc/group" ''
    root:x:0:
    agent:x:${toString uid}:
  '';
  nsswitch = pkgs.writeTextDir "etc/nsswitch.conf" ''
    passwd: files
    group: files
    hosts: files dns
  '';
  fonts = pkgs.makeFontsConf {
    fontDirectories = [
      pkgs.dejavu_fonts
      pkgs.noto-fonts-cjk-sans
      pkgs.noto-fonts-color-emoji
    ];
  };
  claudeSettings = pkgs.writeText "teammate-claude.json" (
    builtins.toJSON { hasCompletedOnboarding = true; }
  );

  # The same desktop a Macro computer's units run, as processes the
  # entrypoint keeps up.
  displayCommand = "${pkgs.tigervnc}/bin/Xvnc ${closure.display} -geometry 1920x1080 -depth 24 -rfbport ${toString closure.vncPort} -interface 127.0.0.1 -localhost -SecurityTypes None -UseBlacklist 0 -AlwaysShared -SendPrimary=0 -nolisten tcp -nolisten local";
  browserCommand = lib.concatStringsSep " " [
    (lib.getExe pkgs.chromium)
    "--user-data-dir=${volume}/browser"
    "--remote-debugging-address=127.0.0.1"
    "--remote-debugging-port=${toString closure.cdpPort}"
    "--force-renderer-accessibility"
    "--no-first-run"
    "--no-default-browser-check"
    "--disable-dev-shm-usage"
    "--password-store=basic"
    "--start-maximized"
  ];
  soundCommand = "${lib.getExe' pkgs.pulseaudio "pulseaudio"} --daemonize=no --exit-idle-time=-1 --log-target=stderr -n --file=${closure.soundConfig}";
  busCommand = "${lib.getExe' pkgs.dbus "dbus-daemon"} --nofork --nopidfile --config-file=${closure.busConfig}";

  entrypoint = pkgs.writeShellApplication {
    name = "teammate-entrypoint";
    runtimeInputs = [ pkgs.coreutils ];
    text = ''
      desktop_runtime=${desktopRuntime}
      runtime_control=${runtimeTmp}/control
      browser_profile=${volume}/browser
      display_socket=/tmp/.X11-unix/X1
      bus_command=${lib.escapeShellArg busCommand}
      display_command=${lib.escapeShellArg displayCommand}
      openbox_command=${lib.getExe' pkgs.openbox "openbox"}
      sound_command=${lib.escapeShellArg soundCommand}
      browser_command=${lib.escapeShellArg browserCommand}
      boot_command=(${lib.getExe closure.startAgent} run)
      agent_stopped=${lib.getExe closure.agentStopped}
      claude_settings=${claudeSettings}
    ''
    + builtins.readFile ./files/teammate-entrypoint;
  };

  environment = closure.environment // {
    HOME = home;
    USER = "agent";
    SHELL = "${pkgs.bashInteractive}/bin/bash";
    PATH = "${tools}/bin";
    LANG = "C.UTF-8";
    CLAUDE_CONFIG_DIR = "${home}/.claude";
    MUPPET_CREDENTIALS_FILE = "${credentials}/agent.env";
    # The runtime hides this directory from its children with bubblewrap,
    # as it hides systemd's on a Macro computer.
    CREDENTIALS_DIRECTORY = credentials;
    MUPPET_RESTART_FILE = "${volume}/.restart";
    HARNESSD_STATE_DIRECTORY = noSignIn;
    PULSE_RUNTIME_PATH = "${desktopRuntime}/pulse";
    FONTCONFIG_FILE = "${fonts}";
    SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
    GIT_SSL_CAINFO = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
  };
in
pkgs.dockerTools.streamLayeredImage {
  name = "teammate-runtime";
  tag = "latest";
  contents = [
    passwd
    group
    nsswitch
    pkgs.dockerTools.binSh
    pkgs.dockerTools.usrBinEnv
    pkgs.dockerTools.caCertificates
  ];
  # Mount points exist in the image (the root is read-only). The agent's
  # volume is owned by its uid, so a fresh named volume is too.
  fakeRootCommands = ''
    mkdir -p .${volume} .${credentials} .${runtimeTmp} .${noSignIn} tmp
    chown ${toString uid}:${toString uid} .${volume}
    chmod 0700 .${volume}
    # Docker gives a --tmpfs the mode (not the owner) of the directory it
    # covers: the entrypoint makes its own 0700 directory in each.
    chmod 1777 tmp .${runtimeTmp}
  '';
  config = {
    User = "${toString uid}:${toString uid}";
    WorkingDir = volume;
    Entrypoint = [
      (lib.getExe pkgs.tini)
      "--"
      (lib.getExe entrypoint)
    ];
    Env = lib.mapAttrsToList (name: value: "${name}=${value}") environment;
    Labels."org.opencontainers.image.title" = "Macro teammate runtime";
  };
  passthru = {
    inherit closure environment;
  };
}
