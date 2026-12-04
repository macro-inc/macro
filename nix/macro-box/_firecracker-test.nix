# Runs a Firecracker computer's restore in a QEMU NixOS test: `_guest.nix`
# with `_firecracker-restore.nix` (not the Firecracker kernel or disks), a
# stand-in MMDS on 169.254.169.254. A "restore" is what the host does after
# resuming: write the identity to MMDS and start macro-restore (the RNG reseed
# at a VM generation change is the kernel's, checked on Firecracker).
{
  pkgs,
  guest,
  macrod,
  harnessd,
}:
let
  identity =
    id: role:
    builtins.toJSON {
      inherit id role;
      image = "macro-box-agent/2030-01-01a";
      # 2030-01-01T00:00:00Z
      time_unix_ms = 1893456000000;
      network = {
        mac = "06:00:0a:c8:07:02";
        address = "10.200.7.2/24";
        gateway = "10.200.7.1";
        dns = [ "10.200.7.1" ];
      };
    };
  enrollment = pkgs.writeText "enrollment.json" (
    builtins.toJSON {
      generation = 1;
      computer_id = "00000000-0000-0000-0000-00000000000c";
      pairing_id = "00000000-0000-0000-0000-00000000000a";
      device_secret = "mhds_test";
      name = "Agent computer";
      role = "agent";
      deployment = {
        agent_harness_url = "http://127.0.0.1:41009/agent-harness/";
        document_storage_url = "http://127.0.0.1:41009/dss";
        app_url = "http://127.0.0.1:41009";
        egress_url = "http://127.0.0.1:41009";
      };
    }
  );
  # What the service sends an agent's computer; the repo is unreachable.
  agentEnvironment = pkgs.writeText "agent-environment.json" (
    builtins.toJSON {
      MACRO_REPO_URL = "http://127.0.0.1:9/repo.git";
      MACRO_REPO_TOKEN = "test-token";
      MACRO_AGENT_USER_ID = "macro|ada@example.com";
      MACRO_AGENT_NAME = "Applied";
    }
  );
in
pkgs.testers.runNixOSTest {
  name = "macro-box-firecracker-restore";
  # The guest sets nixpkgs.config (Claude Code is unfree).
  node.pkgsReadOnly = false;
  nodes.machine = {
    imports = [
      guest
      ./_firecracker-restore.nix
    ];
    macro.box.macrod = macrod;
    macro.box.harnessd.package = harnessd;
    virtualisation.memorySize = 4096;
    virtualisation.cores = 2;
    virtualisation.diskSize = 4096;
    # /dev/vdb, the computer's volume (no placeholder swap in QEMU).
    virtualisation.emptyDiskImages = [ 256 ];
    # The test VM's own fileSystems replace the guest's.
    virtualisation.fileSystems."/home" = {
      device = "/dev/vdb";
      fsType = "ext4";
      options = [ "noauto" ];
    };
    # The test VM's eth0 is QEMU's user network; nothing answers on the
    # computer's address, and nothing needs to.
    networking.usePredictableInterfaceNames = false;
    # Macro on loopback for the agent computer's enrollment: it claims the
    # pairing, and the runtime websocket hands macrod the agent's environment.
    systemd.services.fake-macro = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-fake-macro.py} 41009 ${agentEnvironment}";
    };
    systemd.services.test-mmds = {
      wantedBy = [ "multi-user.target" ];
      before = [ "macro-restore.service" ];
      requiredBy = [ "macro-restore.service" ];
      serviceConfig = {
        ExecStartPre = "${pkgs.iproute2}/bin/ip address replace 169.254.169.254/32 dev lo";
        ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-mmds.py}";
        StateDirectory = "test-mmds/macro";
      };
    };
  };
  testScript = ''
    macro_uid = 1000
    macro_session = f"user@{macro_uid}.service"

    def restore(identity_json):
        machine.succeed(f"echo '{identity_json}' > /var/lib/test-mmds/macro/identity.json")
        before = machine.succeed("systemctl show macro-restore.service --property=InvocationID --value")
        # What the host runs through firecracker-guest-agent.
        machine.succeed("systemctl start macro-restore.service")
        after = machine.succeed("systemctl show macro-restore.service --property=InvocationID --value")
        assert after != before, after

    machine.wait_for_unit("multi-user.target")

    with subtest("the golden boot leaves /home and what needs it alone"):
        machine.wait_until_succeeds("journalctl -u macro-restore.service | grep -F 'no identity in MMDS'")
        machine.fail("mountpoint -q /home")
        machine.fail("test -e /run/macro/home-ready")
        for unit in ["home.mount", "macrod-enroll.service", "macrod.service", "harnessd.service", "docker.service", macro_session]:
            machine.fail(f"systemctl is-active --quiet {unit}")
        machine.succeed("systemctl is-active --quiet docker.socket")
        golden_id = machine.succeed("cat /etc/machine-id").strip()
        # The host attaches the computer's volume already formatted.
        machine.succeed("mkfs.ext4 -q -L home /dev/vdb")

    with subtest("only root reaches MMDS"):
        token = "curl -s --max-time 2 -X PUT -H 'X-metadata-token-ttl-seconds: 60' http://169.254.169.254/latest/api/token"
        machine.succeed(token)
        machine.fail(f"runuser -u macro -- {token}")
        machine.fail(f"runuser -u nobody -- {token}")

    with subtest("a restore takes the identity from MMDS and mounts /home"):
        restore('${identity "computer-a" "person"}')
        first_id = machine.succeed("cat /etc/machine-id").strip()
        assert first_id != golden_id, first_id
        machine.succeed("date --utc +%Y | grep -x 2030")
        # The image this boot runs, for the agent's spans.
        machine.succeed("stat -c '%U %a' /run/macro/image | grep -x 'root 644'")
        machine.succeed("grep -x macro-box-agent/2030-01-01a /run/macro/image")
        machine.wait_until_succeeds("ip -4 address show dev eth0 | grep -F 10.200.7.2/24")
        machine.succeed("ip -4 address show dev eth0 | grep -F 169.254.0.2/16")
        # The guest keeps the golden's MAC (its own netns makes the host's moot).
        machine.fail("ip link show dev eth0 | grep -F 06:00:0a:c8:07:02")
        machine.wait_until_succeeds("ip route show default | grep -F 'via 10.200.7.1'")
        # systemd mounts it on the way to macrod, after macro-restore answered.
        machine.wait_until_succeeds("findmnt --noheadings --output SOURCE,FSTYPE /home | grep -x '/dev/vdb ext4'")
        machine.succeed("stat -c '%U %a' /home/macro | grep -x 'macro 700'")
        machine.succeed("test -L /home/macro/.macrod/adapters/@agentclientprotocol/claude-agent-acp*")
        machine.succeed("test -d /home/.system/macrod")
        machine.wait_for_unit("macro-home.target")
        machine.wait_for_unit("harnessd.service")
        machine.wait_for_unit(macro_session)
        machine.wait_until_succeeds("journalctl -u macrod-enroll.service | grep -F 'put the Enrollment JSON at macro.enrollment'")

    with subtest("a person's computer gives macro sudo and Docker, and runs no agent"):
        machine.succeed("runuser -u macro -- sudo -n true")
        machine.succeed("getfacl -p /run/docker.sock | grep -x 'user:macro:rw-'")
        machine.fail("test -e /run/macro-agent-inbox")
        machine.fail("systemctl is-active --quiet macro-agent.target")
        machine.fail("systemctl is-active --quiet macro-agent-display.service")
        # Even with an inbox (made here by hand), the apply unit refuses an
        # agent environment on a person's computer.
        machine.succeed("install -d -m 0700 -o macro -g macro /run/macro-agent-inbox")
        machine.succeed("runuser -u macro -- sh -c 'echo MACRO_AGENT_NAME=Ada > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
        machine.fail("systemctl start macro-agent-apply.service")
        machine.succeed("journalctl -u macro-agent-apply.service | grep -F 'refusing an agent environment on a person computer'")
        machine.fail("test -e /var/lib/macrod/agent.env")
        machine.succeed("test ! -e /run/macro-agent-inbox/agent.env")
        machine.succeed("rm -r /run/macro-agent-inbox")
        # Its desktop starts with macro's session, not after an agent.
        machine.fail("test -e /run/macro/desktop-deferred")
        machine.fail("systemctl is-active --quiet macro-agent-desktop.timer")
        machine.wait_for_open_port(5900)

    with subtest("a drive the host grows grows its mounted filesystem"):
        # drive1 is the root disk (vda); drive2, the first empty disk, is /dev/vdb.
        machine.send_monitor_command("block_resize drive2 512M")
        machine.wait_until_succeeds("test $(df --output=size -BM /home | tail -1 | tr -dc 0-9) -gt 400")

    with subtest("a repeated restore of the same computer keeps its machine id and files"):
        machine.succeed("echo kept > /home/macro/work/kept && chown macro: /home/macro/work/kept")
        restore('${identity "computer-a" "person"}')
        machine.succeed("journalctl -u macro-restore.service | grep -F 'woke as computer-a'")
        assert machine.succeed("cat /etc/machine-id").strip() == first_id
        machine.succeed("grep -x kept /home/macro/work/kept")

    with subtest("another computer's identity gets another machine id"):
        machine.succeed("cp ${enrollment} /var/lib/test-mmds/macro/enrollment.json")
        restore('${identity "computer-b" "agent"}')
        second_id = machine.succeed("cat /etc/machine-id").strip()
        assert second_id not in (golden_id, first_id), second_id

    with subtest("an agent's computer gives macro no sudo and installs the agent's environment"):
        machine.fail("runuser -u macro -- sudo -n true")
        machine.wait_for_unit("macro-agent.target")

    with subtest("an agent's desktops start once the agent has started"):
        machine.succeed("systemctl is-active --quiet macro-agent-desktop.path")
        machine.succeed("systemctl is-active --quiet macro-agent-desktop.timer")
        machine.fail("systemctl is-active --quiet macro-agent-desktop.target")
        machine.fail("systemctl is-active --quiet macro-agent-display.service")
        # What the runtime writes once its boot is healthy, as it reports
        # online (MUPPET_LAST_GOOD_FILE).
        last_good = "/home/macro/agent/state/last-good"
        machine.succeed(f"runuser -u macro -- sh -c 'echo 0000000000000000000000000000000000000000 > {last_good}'")
        machine.wait_for_unit("macro-agent-desktop.target")
        machine.wait_for_unit("macro-agent-display.service")
        machine.wait_for_unit("macro-agent-browser.service")
        machine.wait_for_unit("macro-desktop.service")
        machine.succeed(f"rm {last_good}")

    with subtest("the service's ApplyAgent reaches the agent through macrod and starts it"):
        # macrod enrolls from MMDS against the fake Macro, which sends
        # ApplyAgent as soon as macrod's runtime websocket opens.
        machine.wait_until_succeeds("journalctl -u fake-macro -o cat | grep -F 'sent applyAgent'", timeout=120)
        machine.wait_until_succeeds("grep -Fx 'MACRO_AGENT_NAME=\"Applied\"' /var/lib/macrod/agent.env", timeout=60)
        machine.succeed("stat -c '%U %a' /var/lib/macrod/agent.env | grep -x 'macro 600'")
        machine.wait_until_succeeds("journalctl -u macro-agent.service -o cat | grep -F 'Started Macro agent teammate'")
        machine.wait_until_succeeds("test ! -e /run/macro-agent-inbox/agent.env")

    with subtest("macro's own write to the inbox is installed the same way"):
        # The fake Macro sends ApplyAgent again on every reconnect, which
        # would replace what this test writes.
        machine.succeed("systemctl stop fake-macro.service")
        # What macrod stages for ApplyAgent: the setup trace first, then the
        # environment, written aside and renamed in whole.
        trace = "00-11111111111111111111111111111111-2222222222222222-01"
        machine.succeed(f"runuser -u macro -- sh -c 'printf %s {trace} > /run/macro-agent-inbox/setup-traceparent'")
        machine.succeed("runuser -u macro -- sh -c 'echo MACRO_AGENT_NAME=Ada > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
        machine.wait_until_succeeds("grep -x MACRO_AGENT_NAME=Ada /var/lib/macrod/agent.env")
        machine.succeed("stat -c '%U %a' /var/lib/macrod/agent.env | grep -x 'macro 600'")
        machine.wait_until_succeeds("test ! -e /run/macro-agent-inbox/agent.env")
        # The setup trace is installed root-owned and read-only, once.
        machine.succeed(f"grep -x {trace} /run/macrod/agent-traceparent")
        machine.succeed("stat -c '%U %a' /run/macrod/agent-traceparent | grep -x 'root 644'")
        machine.succeed("test ! -s /run/macro-agent-inbox/setup-traceparent")
        # A trace that can't be installed doesn't stop the environment, and
        # stays in the inbox for the next delivery.
        machine.succeed("rm -f /run/macrod/agent-traceparent && mkdir /run/macrod/agent-traceparent.new")
        machine.succeed(f"runuser -u macro -- sh -c 'printf %s {trace} > /run/macro-agent-inbox/setup-traceparent'")
        machine.succeed("runuser -u macro -- sh -c 'echo MACRO_AGENT_NAME=Bea > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
        machine.wait_until_succeeds("grep -x MACRO_AGENT_NAME=Bea /var/lib/macrod/agent.env")
        machine.succeed("test ! -e /run/macrod/agent-traceparent")
        machine.succeed(f"grep -x {trace} /run/macro-agent-inbox/setup-traceparent")
        machine.succeed("rmdir /run/macrod/agent-traceparent.new")
        machine.succeed("runuser -u macro -- sh -c 'echo MACRO_AGENT_NAME=Ada > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
        machine.wait_until_succeeds("grep -x MACRO_AGENT_NAME=Ada /var/lib/macrod/agent.env")
        machine.succeed(f"grep -x {trace} /run/macrod/agent-traceparent")
        machine.succeed("test ! -s /run/macro-agent-inbox/setup-traceparent")
        # A symlink macro plants in its inbox can't make root read or write
        # through it.
        shadow = machine.succeed("sha256sum /etc/shadow")
        machine.succeed("runuser -u macro -- ln -sfn /etc/shadow /run/macro-agent-inbox/agent.env")
        machine.wait_until_succeeds("journalctl -u macro-agent-apply.service -o cat | grep -F \"macro cannot read its inbox's agent.env\"")
        machine.fail("test -e /var/lib/macrod/agent.env.new")
        machine.succeed("grep -x MACRO_AGENT_NAME=Ada /var/lib/macrod/agent.env")
        assert machine.succeed("sha256sum /etc/shadow") == shadow
        machine.succeed("test ! -e /run/macro-agent-inbox/agent.env.claimed")
        # A directory staged as agent.env is refused and removed, and the next
        # delivery is installed.
        machine.succeed("runuser -u macro -- mkdir /run/macro-agent-inbox/agent.env")
        machine.wait_until_succeeds("test ! -e /run/macro-agent-inbox/agent.env")
        machine.wait_until_succeeds("test ! -e /run/macro-agent-inbox/agent.env.claimed")
        machine.succeed("runuser -u macro -- sh -c 'echo MACRO_AGENT_NAME=Cy > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
        machine.wait_until_succeeds("grep -x MACRO_AGENT_NAME=Cy /var/lib/macrod/agent.env")
        machine.succeed("runuser -u macro -- sh -c 'echo MACRO_AGENT_NAME=Ada > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
        machine.wait_until_succeeds("grep -x MACRO_AGENT_NAME=Ada /var/lib/macrod/agent.env")
        # One over 64 KiB is refused whole, not installed in part.
        machine.succeed("runuser -u macro -- sh -c '{ echo MACRO_AGENT_NAME=Big; head -c 70000 /dev/zero | tr \"\\\\0\" x; } > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
        machine.wait_until_succeeds("journalctl -u macro-agent-apply.service -o cat | grep -F 'refusing an agent environment over 65536 bytes'")
        machine.succeed("grep -x MACRO_AGENT_NAME=Ada /var/lib/macrod/agent.env")
        machine.succeed("test ! -e /run/macro-agent-inbox/agent.env")
        machine.succeed("test ! -e /var/lib/macrod/agent.env.new")

    with subtest("a cold boot of a restored computer mounts its /home at boot"):
        # Lingering stays enabled on the root disk, so logind starts macro's
        # session at boot, before macro-restore has the role.
        machine.shutdown()
        machine.start()
        machine.wait_for_unit("macro-home.target")
        machine.succeed("grep -x kept /home/macro/work/kept")
        machine.wait_for_unit(macro_session)
        assert machine.succeed("cat /etc/machine-id").strip() == second_id

    with subtest("an agent that never starts still gets its desktops, after a while"):
        # The agent can't clone its repository here, so it never marks a
        # healthy boot: macro's desktop and the agent's wait for the timer.
        machine.wait_for_unit("macro-agent-desktop.target", timeout=120)
        machine.wait_for_unit("macro-agent-browser.service")
        machine.wait_for_unit("macro-desktop.service")
        machine.fail("test -e /run/macro/desktop-deferred")
        machine.wait_for_open_port(5901)
        machine.wait_until_succeeds("curl --silent --fail http://127.0.0.1:9222/json/version", timeout=120)
        def started_us(unit):
            return int(machine.succeed(f"systemctl show {unit} --property=ActiveEnterTimestampMonotonic --value"))
        waited = started_us("macro-agent-display.service") - started_us("macro-agent-desktop.timer")
        assert waited >= 29_000_000, waited
        # macro's lingering session skipped its desktop until then: the
        # marker was there before logind.
        machine.succeed("systemctl show macro-desktop-defer.service --property=Result --value | grep -x success")
        machine.succeed("journalctl -b | grep -F 'ConditionPathExists=!/run/macro/desktop-deferred'")
  '';
}
