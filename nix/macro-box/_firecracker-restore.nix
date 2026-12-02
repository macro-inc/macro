# A Firecracker computer's restore: what the golden snapshot leaves stopped
# (everything that needs /home), and `macro-restore`, which takes the
# computer's identity from MMDS, mounts /home and starts it. Separate from
# `_firecracker.nix` (kernel and disks) so the NixOS test runs it in QEMU.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.macro.box;
  # The customer's volume: the second drive.
  homeDevice = "/dev/vdb";
  # macro-restore writes it once /home's filesystem is there; home.mount
  # asserts it, so nothing mounts the golden snapshot's placeholder.
  homeReady = "/run/macro/home-ready";
  agentBun = import ./_agent-bun.nix { inherit pkgs; };
  agentRuntime = cfg.agent.runtime;
  # Present while macro's own desktop waits for an agent teammate to start
  # (macro-home-setup writes it on an agent's computer; macro-desktop
  # removes it).
  desktopDeferred = "/run/macro/desktop-deferred";
  macroDesktopUnits = [
    "macro-display.service"
    "macro-openbox.service"
    "macro-chromium.service"
  ];
in
{
  config = {
    macro.box.enrollFrom = "mmds";
    macro.box.dataDisk = homeDevice;
    # Not the guest's boot-time mount: macro-restore starts it.
    fileSystems."/home" = lib.mkForce {
      device = homeDevice;
      fsType = "ext4";
      options = [ "noauto" ];
      # No fsck on the way to macrod: ext4's journal recovers at mount.
      noCheck = true;
    };

    # One NIC. The link-local address reaches MMDS (169.254.169.254) in the
    # golden boot; macro-restore adds the computer's own address from MMDS.
    systemd.network.wait-online.enable = false;
    systemd.network.networks."10-eth0" = {
      matchConfig.Name = "eth0";
      address = [ "169.254.0.2/16" ];
      # Static addresses only (macro-restore adds the computer's in a
      # drop-in): no DHCP and no router advertisements, so no lease or DUID.
      networkConfig = {
        LinkLocalAddressing = "no";
        IPv6AcceptRA = false;
      };
      linkConfig.RequiredForOnline = "no";
    };

    # What needs /home waits for it: macro-home.target, which macro-restore
    # starts once /home is mounted. macro-home-setup goes first.
    systemd.targets.macro-home = {
      description = "This computer's /home is mounted";
      requires = [ "home.mount" ];
      after = [ "home.mount" ];
    };
    # What activation and tmpfiles made at boot on the root disk's /home,
    # made again on the volume; then macro's lingering, which starts the
    # display, window manager and browser (on an agent's computer, not
    # before the agent has started: see macro-agent-desktop).
    systemd.services.macro-home-setup = {
      description = "Set up macro's home on this computer's volume";
      wantedBy = [ "macro-home.target" ];
      before = [
        "macrod-enroll.service"
        "macrod.service"
        "harnessd.service"
      ];
      unitConfig.RequiresMountsFor = "/home";
      path = [
        pkgs.coreutils
        config.systemd.package
      ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
      };
      script = ''
        install -d -m 0700 -o macro -g macro /home/macro
        systemd-tmpfiles --create --prefix=/home
        # macro-restore writes the role before it starts macro-home.target,
        # on a cold boot too (/run is empty then), so a missing role is a bug.
        read -r role < /run/macro/role
        if [ "$role" = agent ]; then
          : > ${desktopDeferred}
        fi
        loginctl enable-linger macro
      '';
    };
    systemd.services.macrod-enroll = {
      wantedBy = lib.mkForce [ "macro-home.target" ];
      requires = [ "macro-home-setup.service" ];
      unitConfig.RequiresMountsFor = "/home";
    };
    systemd.services.macrod = {
      wantedBy = lib.mkForce [ "macro-home.target" ];
      unitConfig.RequiresMountsFor = "/home";
    };
    systemd.services.harnessd = {
      wantedBy = lib.mkForce [ "macro-home.target" ];
      requires = [ "macro-home-setup.service" ];
      unitConfig.RequiresMountsFor = "/home";
    };
    # Started by its socket on first use, and never before /home.
    virtualisation.docker.enableOnBoot = false;
    systemd.services.docker = {
      requisite = [ "home.mount" ];
      after = [ "home.mount" ];
    };
    # macro-home-setup enables lingering once macro's home exists.
    users.users.macro.linger = lib.mkForce null;

    systemd.services.macro-restore = {
      description = "Take this computer's identity from MMDS and mount /home";
      # Every boot, for a computer started from its own disk; after a
      # restore the host starts it through its guest agent (the 6.18 vmgenid
      # driver reseeds the RNG but sends no uevent, so the guest cannot see a
      # restore by itself). Without a restore document in MMDS (the golden
      # boot) it changes nothing.
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-networkd.service" ];
      path = [
        pkgs.coreutils
        pkgs.curl
        pkgs.jq
        pkgs.iproute2
        pkgs.util-linux
        pkgs.acl
        config.systemd.package
      ];
      environment = {
        MACRO_HOME_DEVICE = homeDevice;
        MACRO_HOME_READY = homeReady;
      };
      serviceConfig = {
        Type = "oneshot";
        # A safety net: the host's start already reports the failure, with
        # the failing command in the journal.
        Restart = "on-failure";
        RestartSec = "50ms";
        ExecStart = pkgs.writeShellScript "macro-restore" (builtins.readFile ./files/macro-restore);
        StandardOutput = "journal+console";
        StandardError = "journal+console";
      };
    };
    systemd.units."home.mount" = {
      overrideStrategy = "asDropin";
      text = ''
        [Unit]
        AssertPathExists=${homeReady}
      '';
    };
    # A restore resumes the golden's clocks advanced by the golden's age
    # (kvm-clock with the host's clock_realtime), so every watchdog whose last
    # ping predates the snapshot fires at once and kills its daemon (seen on
    # every restore from a golden older than 3 min, and on every wake after a
    # longer hibernation). No systemd watchdogs in a Firecracker computer.
    systemd.services.systemd-homed.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-hostnamed.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-importd.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-journald.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-localed.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-logind.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-machined.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-mountfsd.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-networkd.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-nsresourced.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-oomd.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-portabled.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-resolved.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-sysupdated.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-timedated.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-timesyncd.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-udevd.serviceConfig.WatchdogSec = 0;
    systemd.services.systemd-userdbd.serviceConfig.WatchdogSec = 0;

    # What a restore can leave for after macro-restore has answered the host:
    # networkd reads the identity's drop-in (the address is already set), and
    # for a new identity journald moves to the new machine id and the saved
    # random seed is refreshed; timesyncd resynchronizes the stepped clock.
    systemd.services.macro-restore-settle = {
      description = "Let networkd, journald and timesyncd catch up with a restore";
      path = [
        pkgs.coreutils
        config.systemd.package
      ];
      serviceConfig.Type = "oneshot";
      script = ''
        networkctl reload
        if [ -e /run/macro-restore/new-identity ]; then
          # journald files the journal under the machine id: move the golden's
          # (and this restore's) to the new id, so journalctl keeps showing it.
          read -r old < /run/macro-restore/new-identity
          read -r new < /etc/machine-id
          # Its active files are archived first, so journald starts new ones
          # with their own sequence-number id instead of every computer
          # continuing the golden's.
          systemctl stop systemd-journald.service
          for journal in /var/log/journal /run/log/journal; do
            if [ -d "$journal/$old" ] && [ ! -e "$journal/$new" ]; then
              mv "$journal/$old" "$journal/$new"
            fi
            for active in "$journal/$new"/*.journal; do
              if [ -e "$active" ]; then
                mv "$active" "''${active%.journal}@golden.journal~"
              fi
            done
          done
          # journald also keeps its sequence-number id in a state file in
          # /run, which comes from the golden's memory.
          rm -f /run/systemd/journal/seqnum
          systemctl start systemd-journald.service
          systemctl restart systemd-random-seed.service
          rm /run/macro-restore/new-identity
        fi
        # Without egress its restart can wait a long time.
        systemctl --no-block restart systemd-timesyncd.service
      '';
    };

    # MMDS holds the enrollment until macrod claims it: only root reaches it.
    # Containers' traffic is forwarded, not sent, so drop it on the way in.
    networking.firewall.extraCommands = ''
      iptables -w -C OUTPUT -d 169.254.169.254 -m owner ! --uid-owner 0 -j REJECT 2>/dev/null \
        || iptables -w -I OUTPUT -d 169.254.169.254 -m owner ! --uid-owner 0 -j REJECT
      iptables -w -t raw -C PREROUTING ! -i lo -d 169.254.169.254 -j DROP 2>/dev/null \
        || iptables -w -t raw -I PREROUTING ! -i lo -d 169.254.169.254 -j DROP
    '';
    networking.firewall.extraStopCommands = ''
      iptables -w -D OUTPUT -d 169.254.169.254 -m owner ! --uid-owner 0 -j REJECT 2>/dev/null || true
      iptables -w -t raw -D PREROUTING ! -i lo -d 169.254.169.254 -j DROP 2>/dev/null || true
    '';

    # The host grows a drive by patching it to a larger file, at a restore or
    # later; the kernel announces the new size with RESIZE=1.
    services.udev.extraRules = ''
      ACTION=="change", SUBSYSTEM=="block", KERNEL=="vd[a-z]", ENV{RESIZE}=="1", RUN+="${lib.getExe' config.systemd.package "systemctl"} --no-block start macro-grow@%k.service"
    '';
    # Grow a mounted filesystem to its drive, online through its mount point
    # (systemd-growfs, the resize ioctl). resize2fs on the device fails on the
    # kernel-mounted root, which /proc/mounts names /dev/root.
    systemd.services."macro-grow@" = {
      description = "Grow the filesystem on /dev/%I to its drive";
      path = [ pkgs.util-linux ];
      serviceConfig.Type = "oneshot";
      script = ''
        mountpoint=$(lsblk --noheadings --output MOUNTPOINTS "/dev/$1" | head -n 1)
        if [ -n "$mountpoint" ]; then
          ${config.systemd.package}/lib/systemd/systemd-growfs "$mountpoint"
        fi
      '';
      scriptArgs = "%i";
    };

    # One image for a person's computer and an agent teammate's: the agent's
    # units are in the image (agentMode: macro has no sudo or docker group
    # in /etc), and macro-restore decides from MMDS's identity.role. A
    # person's computer gets sudo from /run/sudoers.d and Docker from an ACL
    # on its socket; an agent's computer starts macro-agent.target.
    macro.box.agentMode = true;
    macro.box.role = null;
    security.sudo.extraConfig = ''
      @includedir /run/sudoers.d
    '';
    systemd.targets.macro-agent = {
      requires = [ "macro-home.target" ];
      after = [ "macro-home.target" ];
    };
    # The agent's units sandbox /home/macro/agent, which macro-home-setup
    # makes on the computer's volume: before it they fail to start (seen as
    # a failed macro-agent-browser, whose start job doesn't retry).
    systemd.paths.macro-agent.wantedBy = lib.mkForce [ "macro-agent.target" ];
    systemd.services.macro-agent-runtime-boot = {
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent = {
      wantedBy = lib.mkForce [ "macro-agent.target" ];
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent-display = {
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent-openbox = {
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent-bus = {
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent-sound = {
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent-browser = {
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.paths.macro-agent-browser-network.wantedBy = lib.mkForce [ "macro-agent.target" ];
    systemd.services.macro-agent-browser-pending = {
      wantedBy = lib.mkForce [ "macro-agent.target" ];
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent-browser-network = {
      wantedBy = lib.mkForce [ "macro-agent.target" ];
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.services.macro-agent-browser-lease = {
      wantedBy = lib.mkForce [ "macro-agent.target" ];
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
    };
    systemd.paths.macro-agent-browser-switch.wantedBy = lib.mkForce [ "macro-agent.target" ];

    # An agent's computer starts its desktops (the agent's :1 and macro's
    # :0, each with a Chromium) only once the agent has started: started at
    # the restore, they compete for the guest's few vCPUs with macrod's
    # enrollment and the agent's start, the way to the agent reporting
    # online. The runtime writes last-good once its boot is healthy, as it
    # reports online; if it hasn't 30 s after the agent's target started
    # (it can't start, or is slow), the desktops start anyway, so its screen
    # comes up. The agent's wakes can start before its healthy boot: its
    # browser, captcha solving, clipboard and call sharing wait up to 45 s
    # for their sockets (teammate's desktop-ready.ts), as does
    # computer-use-linux (_agent.nix). macro's sessions' browser calls wait
    # only 10 s for 9222 (cdp-wait.mjs); a screen viewer retries for ~25 s.
    systemd.targets.macro-agent-desktop = {
      wantedBy = lib.mkForce [ ];
      wants = [ "macro-desktop.service" ];
    };
    systemd.paths.macro-agent-desktop = {
      description = "Start the desktops once the agent teammate has started";
      wantedBy = [ "macro-agent.target" ];
      # Its directory, on the volume: not before paths.target, as a path
      # unit is by default (macro-home-setup comes after basic.target).
      unitConfig.DefaultDependencies = false;
      requires = [ "macro-home-setup.service" ];
      after = [ "macro-home-setup.service" ];
      conflicts = [ "shutdown.target" ];
      before = [ "shutdown.target" ];
      pathConfig = {
        PathChanged = cfg.agent.lastGood;
        Unit = "macro-agent-desktop.target";
      };
    };
    systemd.timers.macro-agent-desktop = {
      description = "Start the desktops if the agent teammate hasn't started in time";
      wantedBy = [ "macro-agent.target" ];
      timerConfig = {
        OnActiveSec = "30s";
        AccuracySec = "1s";
        Unit = "macro-agent-desktop.target";
      };
    };
    # macro's own desktop: its user services skip their start while the
    # marker is there; this removes it and starts them.
    systemd.user.services = lib.genAttrs (map (lib.removeSuffix ".service") macroDesktopUnits) (_: {
      unitConfig.ConditionPathExists = "!${desktopDeferred}";
    });
    # A cold boot of an agent's computer finds lingering already enabled on
    # the root disk, so logind starts macro's session at boot, before
    # macro-restore has the role: mark the desktop deferred first, from the
    # role macro-restore kept for this computer.
    systemd.services.macro-desktop-defer = {
      description = "Defer macro's desktop on an agent teammate's computer";
      wantedBy = [ "sysinit.target" ];
      before = [
        "sysinit.target"
        "systemd-logind.service"
      ];
      after = [ "local-fs.target" ];
      unitConfig.DefaultDependencies = false;
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
      };
      script = ''
        if [ -e /var/lib/macro-restore/role ] && [ "$(< /var/lib/macro-restore/role)" = agent ]; then
          mkdir -p /run/macro
          : > ${desktopDeferred}
        fi
      '';
    };
    systemd.services.macro-desktop = {
      description = "Start macro's desktop on an agent teammate's computer";
      requires = [ "macro-home-setup.service" ];
      wants = [ "user@${toString config.users.users.macro.uid}.service" ];
      after = [
        "macro-home-setup.service"
        "user@${toString config.users.users.macro.uid}.service"
      ];
      path = [
        pkgs.coreutils
        pkgs.util-linux
        config.systemd.package
      ];
      environment.XDG_RUNTIME_DIR = "/run/user/${toString config.users.users.macro.uid}";
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
      };
      script = ''
        rm -f ${desktopDeferred}
        setpriv --reuid=macro --regid=macro --init-groups \
          systemctl --user --no-block start ${lib.escapeShellArgs macroDesktopUnits}
      '';
    };

    # Restored computers start what the golden boot left stopped; read their
    # files now so the snapshot holds them in the page cache.
    systemd.services.macro-prewarm = {
      description = "Read the computer's programs into the page cache";
      wantedBy = [ "multi-user.target" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        Nice = 19;
        IOSchedulingClass = "idle";
      };
      script = ''
        ${lib.getExe' pkgs.findutils "find"} -L \
          ${cfg.macrod} ${cfg.harnessd.package} ${cfg.claudeCode} ${cfg.claudeAgentAcp} ${cfg.chromeDevtoolsMcp} \
          ${pkgs.nodejs_24} ${pkgs.chromium} ${pkgs.tigervnc} ${pkgs.openbox} ${pkgs.docker} \
          -type f -exec cat {} + > /dev/null

        # The agent runtime's start, loaded as it loads on a computer: Bun and
        # just the files that start reads, not all of its node_modules.
        # Without a workspace it stops at the configuration exit (78); it runs
        # as nobody, with none of this unit's environment. Bounded: the golden
        # snapshot waits for this unit, on every computer.
        status=0
        errors=$(${lib.getExe' pkgs.coreutils "timeout"} 60 \
          ${lib.getExe' pkgs.util-linux "setpriv"} --reuid=nobody --regid=nogroup --clear-groups -- \
          env -i BUN_RUNTIME_TRANSPILER_CACHE_PATH=${agentRuntime}/transpiler-cache \
          ${lib.getExe agentBun} ${agentRuntime}/node_modules/@macro-inc/teammate/cli.ts run \
          2>&1 >/dev/null) || status=$?
        if [[ $status != 78 ]]; then
          echo "macro-prewarm: loading the agent runtime exited $status, not 78" >&2
          ${lib.getExe' pkgs.coreutils "tail"} -n 5 <<<"$errors" >&2
          exit 1
        fi
      '';
    };

  };
}
