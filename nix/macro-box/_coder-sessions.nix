# Coding sessions on an agent teammate's computer run as their own user,
# coder, not as macro.
#
# macrod runs as macro and starts each session's harness (Claude Code's ACP
# adapter). On an agent's computer, macro is also the agent: its key
# (/var/lib/macrod/agent.env and the agent's credentials directory), its
# browser profile and state (~macro/agent), the Claude sign-in harnessd
# keeps, and the agent's desktop and browser on loopback. A session running
# as macro could read or drive all of them. As coder it can't:
#
# - every one of those is macro's and mode 0700 or 0600, and /proc of macro's
#   processes is closed to another user;
# - the firewall rejects coder's loopback traffic other than DNS, so the
#   agent's DevTools port, VNC and relay are out of reach;
# - the `claude` wrapper finds no readable sign-in, so a session runs on
#   Macro credits through the gateway macrod hands it, and never on the
#   customer's Claude plan.
#
# macrod starts a session's harness through `macro-coder-session` (its
# `--session-launcher`) in coder's workspace (`--session-workspace`). Only an
# agent's computer does: macro-restore writes those flags for macrod when the
# identity's role is agent (`/run/macro/macrod-sessions.env`). A person's
# computer runs sessions as macro, as before. macro may become coder (sudo,
# for any command) and reads coder's workspace (group coder); coder can
# become nobody and reads nothing of macro's.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  user = "coder";
  home = "/home/${user}";
  workspace = "${home}/work";
  # Kept as macrod starts them: the adapters take the CLI to run from these
  # (macrod's `[harness] env`). The session's gateway credentials arrive in
  # the ACP session request, never in the environment.
  preservedEnvironment = [
    "CLAUDE_CODE_EXECUTABLE"
    "CODEX_PATH"
  ];
  launcher = pkgs.writeShellApplication {
    name = "macro-coder-session";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.util-linux
    ];
    # The harness is found as macro (macrod installs the adapter under
    # macro's home, a link into the store), then sudo starts it as coder,
    # with coder's HOME and a cleared environment but for the adapters' CLI
    # paths, in coder's workspace. It dies with sudo (--pdeathsig), which
    # macrod kills when the session's harness stops.
    text = ''
      if [ "$#" -eq 0 ]; then
        echo "macro-coder-session: no harness command given" >&2
        exit 64
      fi
      found=$(command -v -- "$1") || {
        echo "macro-coder-session: $1 not found" >&2
        exit 127
      }
      # Only a harness in macro's home (macrod's adapters, links into the
      # store) is resolved: coder can't read there. Anything else keeps its
      # name, which a multi-call program needs.
      case $found in
        /home/*) harness=$(realpath --canonicalize-existing -- "$found") ;;
        *) harness=$found ;;
      esac
      shift
      exec /run/wrappers/bin/sudo --non-interactive --user=${user} --set-home \
        --preserve-env=${lib.concatStringsSep "," preservedEnvironment} -- \
        ${lib.getExe' pkgs.util-linux "setpriv"} --pdeathsig KILL -- \
        ${lib.getExe' pkgs.coreutils "env"} --chdir=${workspace} "$harness" "$@"
    '';
  };
in
{
  options.macro.box.coderSessions = {
    launcher = lib.mkOption {
      type = lib.types.package;
      readOnly = true;
      default = launcher;
      description = "`macro-coder-session`: starts a session's harness as coder.";
    };
    workspace = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = workspace;
      description = "The directory coder's sessions run in.";
    };
    limits = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      readOnly = true;
      # sudo opens no systemd session, so coder's sessions stay in
      # macrod.service's cgroup: on an agent's computer macro-restore caps
      # it, below the agent (MemoryMax 75%). Hard caps only: throttling
      # (MemoryHigh, a lower CPUWeight) stalls macrod itself, which then
      # misses its runtime socket's pings and drops the connection that
      # also carries the agent's environment.
      default = {
        MemoryMax = "50%";
        TasksMax = "4096";
      };
      description = "systemd resource limits macro-restore sets on macrod.service on an agent's computer.";
    };
    environmentFile = lib.mkOption {
      type = lib.types.str;
      readOnly = true;
      default = "/run/macro/macrod-sessions.env";
      description = "MACROD_SESSION_ARGS for macrod, written by macro-restore on an agent's computer.";
    };
  };

  config = lib.mkIf config.macro.box.agentMode {
    users.users.${user} = {
      isNormalUser = true;
      uid = 1001;
      group = user;
      inherit home;
      # Its home lives on the computer's volume, made by tmpfiles below.
      createHome = false;
      shell = pkgs.bashInteractive;
    };
    users.groups.${user}.gid = 1001;
    # macrod (as macro) starts sessions in coder's workspace.
    users.users.macro.extraGroups = [ user ];

    security.sudo.extraRules = [
      {
        users = [ "macro" ];
        runAs = user;
        commands = [
          {
            command = "ALL";
            options = [
              "NOPASSWD"
              "SETENV"
            ];
          }
        ];
      }
    ];

    systemd.tmpfiles.settings."10-macro-box-coder" = {
      ${home}.d = {
        inherit user;
        group = user;
        mode = "0750";
      };
      # setgid: what sessions make stays readable to macrod (group coder).
      ${workspace}.d = {
        inherit user;
        group = user;
        mode = "2770";
      };
    };

    environment.systemPackages = [ launcher ];

    # coder reaches the network, but nothing on loopback except the resolver.
    networking.firewall.extraCommands =
      lib.concatMapStrings
        (iptables: ''
          ${iptables} -w -N macro-coder-out 2>/dev/null || ${iptables} -w -F macro-coder-out
          ${iptables} -w -A macro-coder-out -p udp --dport 53 -j RETURN
          ${iptables} -w -A macro-coder-out -p tcp --dport 53 -j RETURN
          ${iptables} -w -A macro-coder-out -p tcp -j REJECT --reject-with tcp-reset
          ${iptables} -w -A macro-coder-out -j REJECT
          ${iptables} -w -C OUTPUT -o lo -m owner --uid-owner ${user} -j macro-coder-out 2>/dev/null || ${iptables} -w -I OUTPUT -o lo -m owner --uid-owner ${user} -j macro-coder-out
        '')
        [
          "iptables"
          "ip6tables"
        ];
    networking.firewall.extraStopCommands =
      lib.concatMapStrings
        (iptables: ''
          ${iptables} -w -D OUTPUT -o lo -m owner --uid-owner ${user} -j macro-coder-out 2>/dev/null || true
        '')
        [
          "iptables"
          "ip6tables"
        ];
  };
}
