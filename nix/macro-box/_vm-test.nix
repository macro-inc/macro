# Boots the guest module in a NixOS test VM and checks the macrod contract,
# the agent tools, nix-ld, and the agent teammate's units and computer use. No enrollment file
# is written, so macrod-enroll must fail with its readable reason. Then a
# second image boots from the same data disk, as an image update does.
# A last VM enrolls from a file against a fake Macro on loopback with
# network-online.target held back, so macrod must connect without it.
{
  pkgs,
  guest,
  macrod,
  harnessd,
}:
let
  # A prebuilt glibc binary as an agent would download it: generic loader,
  # no Nix rpath.
  downloadedBinary = pkgs.runCommand "downloaded-hello" { nativeBuildInputs = [ pkgs.patchelf ]; } ''
    install -Dm0755 ${pkgs.hello}/bin/hello $out/bin/hello
    patchelf --set-interpreter /lib64/ld-linux-x86-64.so.2 --remove-rpath $out/bin/hello
  '';
  # The test VMs' own fileSystems replace the guest's, so the data disk is
  # declared again here.
  dataDisk = {
    macro.box.dataDisk = "/dev/disk/by-id/virtio-data";
    virtualisation.fileSystems."/home" = {
      device = "/dev/disk/by-id/virtio-data";
      fsType = "ext4";
      autoFormat = true;
      neededForBoot = true;
    };
  };
  # A fake agent environment as `macrod enroll` writes it (systemd's quoted
  # KEY="value" lines). Macro itself is unreachable but for the gateway and
  # the agent harness service's browser network
  # (files/test-browser-network.py); the repo is the in-VM git server.
  agentEnvironment =
    repoUrl:
    pkgs.writeText "agent.env" ''
      MACRO_API_KEY="mak_test"
      MACRO_GATEWAY="http://gateway.test:8091"
      OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL="http://127.0.0.1:9"
      OVERRIDE_AUTH_SERVICE_URL="http://127.0.0.1:9"
      OVERRIDE_DOCUMENT_COGNITION_SERVICE_URL="http://127.0.0.1:9"
      OVERRIDE_AGENT_HARNESS_SERVICE_URL="http://harness.test:8091"
      OVERRIDE_SCHEDULED_ACTION_SERVICE_URL="http://127.0.0.1:9"
      OVERRIDE_MCP_SERVICE_URL="http://127.0.0.1:9"
      OVERRIDE_CONNECTION_GATEWAY_WEBSOCKET_URL="ws://127.0.0.1:9"
      ANTHROPIC_BASE_URL="http://127.0.0.1:9/anthropic"
      ANTHROPIC_AUTH_TOKEN="test-gateway-token"
      MACRO_REPO_URL="${repoUrl}"
      MACRO_REPO_TOKEN="test-token"
      MACRO_AGENT_USER_ID="macro|ada@example.com"
      MACRO_AGENT_NAME="Ada"
    '';
  # What the service would send an agent's computer, sent to a person's.
  refusedAgentEnvironment = pkgs.writeText "agent-environment.json" (
    builtins.toJSON { MACRO_AGENT_NAME = "Refused"; }
  );
  goodAgentEnvironment = agentEnvironment "http://127.0.0.1:8080/repo.git";
  # The residential network the stand-in Macro answers, as the agent harness
  # service fills it: the leased proxy `proxyId` on the stand-in pool at `poolPort`,
  # its lease `generation`, Macro's own host bypassed.
  residentialNetwork =
    proxyId: poolPort: generation:
    pkgs.writeText "browser-network.json" (
      builtins.toJSON {
        mode = "residential";
        inherit proxyId generation;
        country = "DE";
        timeZone = "Europe/Berlin";
        locale = "de-DE";
        upstream = {
          scheme = "http";
          host = "127.0.0.1";
          port = poolPort;
          username = "pool-user";
          password = "pool-pass";
        };
        bypass = [ "macro.test" ];
      }
    );
  # Proxies the stand-in leases: two that work, one whose pool is down.
  proxyA = "00000000-0000-4000-8000-00000000000a";
  proxyB = "00000000-0000-4000-8000-00000000000b";
  proxyC = "00000000-0000-4000-8000-00000000000c";
  credentialedAgentEnvironment = agentEnvironment "http://agent:test-token@127.0.0.1:8080/repo.git";
  # The repo agent_git renders: the starter agent without its packages.
  starterAgent = pkgs.lib.fileset.toSource {
    root = ../../packages/starter-agent;
    fileset = pkgs.lib.fileset.difference ../../packages/starter-agent (
      pkgs.lib.fileset.maybeMissing ../../packages/starter-agent/node_modules
    );
  };
in
pkgs.testers.runNixOSTest {
  name = "macro-box";
  # The guest sets nixpkgs.config (Claude Code is unfree).
  node.pkgsReadOnly = false;
  nodes.machine = {
    imports = [
      guest
      dataDisk
    ];
    macro.box.macrod = macrod;
    macro.box.harnessd.package = harnessd;
    virtualisation.memorySize = 4096;
    virtualisation.cores = 4;
    virtualisation.diskSize = 4096;
    virtualisation.emptyDiskImages = [
      {
        size = 1024;
        driveConfig.deviceExtraOpts.serial = "data";
      }
    ];
    environment.etc."macro-box-test/hello".source = "${downloadedBinary}/bin/hello";
  };
  # The next image: a fresh root disk and machine's data disk.
  nodes.updated = {
    imports = [
      guest
      dataDisk
    ];
    macro.box.macrod = macrod;
    macro.box.harnessd.package = harnessd;
    virtualisation.memorySize = 4096;
    virtualisation.diskSize = 4096;
    virtualisation.qemu.drives = [
      {
        name = "data";
        file = ''"$TMPDIR"/../vm-state-machine/empty0.qcow2'';
        deviceExtraOpts.serial = "data";
      }
    ];
    environment.etc."macro-box-image".text = "v2";
  };
  # An agent teammate's computer (agentMode): macro has no sudo or docker,
  # and the agent's units run against an in-VM agent_git and an
  # unreachable Macro.
  nodes.agent = {
    imports = [ guest ];
    macro.box = {
      inherit macrod;
      harnessd.package = harnessd;
      agentMode = true;
      dataDisk = null;
      # Prints the environment the `claude` wrapper hands it.
      claudeCode = pkgs.writeShellScriptBin "claude" "env";
      # It has no first run to seed from.
      claudeCodeFirstRunSeed = false;
    };
    virtualisation.memorySize = 4096;
    virtualisation.cores = 4;
    virtualisation.diskSize = 4096;
    # The agent's repo, served as agent_git serves it.
    systemd.services.test-git-server = {
      wantedBy = [ "multi-user.target" ];
      path = [ pkgs.git ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-git-server.py}";
    };
    # Macro's gateway (gateway.test) and agent harness service
    # (harness.test), Macro's own host (macro.test) and any other site
    # (site.test), and the residential pool.
    networking.hosts."127.0.0.1" = [
      "gateway.test"
      "harness.test"
      "macro.test"
      "site.test"
    ];
    systemd.services.test-macro = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} macro 8091";
    };
    systemd.services.test-pool = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} pool 3128";
    };
    # A second residential proxy, for a lease that moves (3129 is a pool
    # that is down).
    systemd.services.test-pool-other = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} pool 3130";
    };
    # The lease's rhythm, seconds instead of minutes; the busy marker's
    # staleness and limit stay as they ship.
    systemd.services.macro-agent-browser-lease.environment = {
      RESIDENTIAL_SECONDS = pkgs.lib.mkForce "4";
      DIRECT_SECONDS = pkgs.lib.mkForce "3";
      BUSY_POLL_SECONDS = pkgs.lib.mkForce "1";
      LEASE_EXPIRY_SECONDS = pkgs.lib.mkForce "12";
      RESIDENTIAL_RETRY_SECONDS = pkgs.lib.mkForce "30";
    };
    systemd.services.macro-agent-browser-network-restart.environment.SWITCH_RETRY_SECONDS =
      pkgs.lib.mkForce "5";
  };
  # A computer whose enrollment succeeds against a fake Macro on loopback
  # while network-online.target is held back for good: enrollment, the claim
  # and macrod's runtime connection must not wait for it.
  nodes.enrolled = {
    imports = [ guest ];
    macro.box = {
      inherit macrod;
      harnessd.package = harnessd;
      dataDisk = null;
      enrollFrom = "file:/etc/macro-box-test/enrollment.json";
    };
    virtualisation.memorySize = 2048;
    virtualisation.cores = 2;
    virtualisation.diskSize = 4096;
    environment.etc."macro-box-test/enrollment.json".text = builtins.toJSON {
      generation = 1;
      computer_id = "00000000-0000-0000-0000-00000000000c";
      pairing_id = "00000000-0000-0000-0000-00000000000a";
      device_secret = "mhds_test";
      name = "Boot path";
      role = "person";
      deployment = {
        agent_harness_url = "http://127.0.0.1:41009/agent-harness/";
        document_storage_url = "http://127.0.0.1:41009/dss";
        app_url = "http://127.0.0.1:41009";
        egress_url = "http://127.0.0.1:41009";
      };
    };
    systemd.services.fake-macro = {
      wantedBy = [ "multi-user.target" ];
      # It hands this person's computer an agent environment, which macrod
      # must refuse.
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-fake-macro.py} 41009 ${refusedAgentEnvironment}";
    };
    # network-online.target is never reached.
    systemd.services.systemd-networkd-wait-online.serviceConfig = {
      ExecStart = pkgs.lib.mkForce [
        ""
        "${pkgs.coreutils}/bin/sleep infinity"
      ];
      TimeoutStartSec = "infinity";
    };
  };
  testScript =
    { nodes, ... }:
    ''
      import json

      machine.wait_for_unit("multi-user.target")

      with subtest("enrollment fails with a reason when the enrollment is missing"):
          machine.wait_until_fails("systemctl is-active --quiet macrod-enroll.service")
          machine.succeed("journalctl -u macrod-enroll.service | grep -F 'enrollment file /run/macro/enrollment.json is missing'")

      with subtest("a person's image has no agent inbox"):
          machine.fail("test -e /run/macro-agent-inbox")
          machine.fail("systemctl cat macro-agent-apply.service")

      with subtest("macrod runs as macro after enrollment"):
          after = machine.succeed("systemctl show macrod.service --property=After --value")
          assert "macrod-enroll.service" in after, after
          machine.succeed("[ $(systemctl show macrod.service --property=User --value) = macro ]")
          machine.succeed("[ $(systemctl show macrod.service --property=Restart --value) = always ]")
          machine.succeed("[ $(systemctl show macrod.service --property=WorkingDirectory --value) = /home/macro/work ]")

      with subtest("an enrollment that succeeds late still starts macrod"):
          machine.succeed("[ $(systemctl show macrod.service --property=ConditionResult --value) = no ]")
          assert "macrod-enroll.service" not in machine.succeed("systemctl show macrod.service --property=Requires --value")
          # The next retry succeeds, as one does once the socket shows up.
          machine.succeed(
              "mkdir -p /run/systemd/system/macrod-enroll.service.d && "
              + "printf '[Service]\\nExecStartPre=\\nExecStart=\\nExecStart=/bin/sh -c \"printf x > /var/lib/macrod/enrolled\"\\n' "
              + "> /run/systemd/system/macrod-enroll.service.d/late.conf && systemctl daemon-reload"
          )
          machine.wait_for_unit("macrod-enroll.service")
          machine.wait_until_succeeds("[ -n \"$(systemctl show macrod.service --property=InvocationID --value)\" ]")
          machine.succeed("rm -r /run/systemd/system/macrod-enroll.service.d && systemctl daemon-reload")

      with subtest("Claude Code's ACP adapter needs no install"):
          environment = machine.succeed("systemctl show macrod-enroll.service --property=Environment --value").strip()
          machine.succeed(
              f"systemd-run --quiet --wait --pipe --collect --property='Environment={environment}' "
              + "macrod detect-agents | jq --exit-status "
              + "'any(.agents[]; .id == \"claude-code\" and .needs_install == false)'"
          )

      with subtest("agent tools are on macro's PATH"):
          machine.succeed("su - macro -c 'command -v claude herdr docker chromium node git uv'")
          machine.succeed("su - macro -c 'docker info' >&2")
          machine.succeed("su - macro -c 'test -f ~/.claude/skills/this-machine/SKILL.md && test -O ~/.claude.json'")
          # herdr's official skill, from the source herdr was built from.
          machine.succeed("cmp /home/macro/.claude/skills/herdr/SKILL.md ${nodes.machine.macro.box.herdrSource}/skills/herdr/SKILL.md")
          machine.succeed("grep -F 'HERDR_ENV=1' /etc/skel/.claude/skills/herdr/SKILL.md && test -s /etc/skel/.claude/skills/herdr/LICENSE")
          machine.succeed("su - macro -c '/bin/bash -c true'")

      with subtest("downloaded glibc binaries run through nix-ld"):
          machine.succeed("su - macro -c 'cp /etc/macro-box-test/hello /tmp/hello && /tmp/hello'")

      with subtest("the desktop and browser start for macro"):
          machine.wait_for_open_port(5900)
          machine.wait_for_open_port(9222)
          machine.succeed("curl --fail http://127.0.0.1:9222/json/version")

      with subtest("sessions get chrome-devtools MCP servers from the socket"):
          import json, shlex
          user_systemctl = "systemctl --machine=macro@ --user"
          machine.wait_until_succeeds(f"{user_systemctl} is-active macro-chrome-devtools-mcp.socket")
          machine.wait_until_succeeds("su - macro -c 'test -S ~/.cache/macro-mcp/chrome-devtools.sock'")
          # Nothing runs before the first session.
          machine.fail(f"{user_systemctl} is-active macro-chrome-devtools-mcp.service")
          # The connector in ~/.claude.json reaches a server that answers.
          server = json.loads(machine.succeed("cat /home/macro/.claude.json"))["mcpServers"]["chrome-devtools"]
          connector = shlex.join([server["command"], *server["args"]])
          initialize = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}})
          # The first session starts the server on demand, which on a loaded
          # machine takes longer than the 10 s a fixed window allowed (seen on
          # a builder running three VM tests at once): wait up to 60 s for the
          # answer, and return as soon as it comes.
          probe = (
              "coproc MCP { timeout 70 " + connector + "; }; "
              + f"echo {shlex.quote(initialize)} >&\"''${{MCP[1]}}\"; "
              + "IFS= read -r -t 60 answer <&\"''${MCP[0]}\"; "
              + "kill \"$MCP_PID\" 2>/dev/null; printf '%s\\n' \"$answer\""
          )
          for _ in range(2):
              line = machine.succeed(f"su - macro -c {shlex.quote(probe)}")
              assert line.strip(), "the chrome-devtools MCP server didn't answer initialize in 60 s"
              answer = json.loads(line)
              assert answer["result"]["serverInfo"]["name"], answer
          machine.succeed(f"{user_systemctl} is-active macro-chrome-devtools-mcp.service")

      with subtest("a browser call right after Chromium starts waits for its DevTools port"):
          # As right after a restore: the session's first browser call comes
          # before Chromium listens on 9222.
          machine.succeed(f"{user_systemctl} stop macro-chromium.service")
          machine.wait_until_fails("curl --silent http://127.0.0.1:9222/json/version")
          calls = "\n".join(json.dumps(message) for message in [
              {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}},
              {"jsonrpc": "2.0", "method": "notifications/initialized"},
              {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "list_pages", "arguments": {}}},
          ])
          # A window long enough for a loaded machine (the server's and
          # Chromium's cold starts); the wait below returns at the answer.
          call = f"(echo {shlex.quote(calls)}; sleep 60) | timeout 70 {connector} > /tmp/browser-call.out"
          machine.succeed(f"su - macro -c {shlex.quote(call)} >&2 &")
          machine.sleep(2)
          machine.succeed(f"{user_systemctl} start macro-chromium.service")
          answer = json.loads(machine.wait_until_succeeds("grep '\"id\":2' /tmp/browser-call.out", timeout=60))
          assert not answer["result"].get("isError"), answer

      with subtest("an image update keeps homes, credentials and enrollment"):
          machine.succeed("findmnt --noheadings --output SOURCE /home | grep -F /dev/vd")
          machine.succeed("su - macro -c 'echo token > ~/.claude/.credentials.json && echo notes > ~/work/notes.txt'")
          # What a successful enrollment leaves behind.
          machine.succeed("printf 'mc-01900000000070008000000000000001\\n1\\n' > /var/lib/macrod/enrolled")
          machine.shutdown()

          updated.wait_for_unit("multi-user.target")
          updated.succeed("grep -Fx v2 /etc/macro-box-image")
          updated.succeed("su - macro -c 'grep -Fx token ~/.claude/.credentials.json && grep -Fx notes ~/work/notes.txt'")
          updated.succeed("grep -Fx mc-01900000000070008000000000000001 /var/lib/macrod/enrolled")
          # Enrollment runs on every boot; with a marker and no source the
          # check passes and leaves `macrod enroll` to keep the enrollment.
          updated.wait_until_succeeds("test $(systemctl show macrod-enroll.service --property=ActiveState --value) = active")
          updated.succeed("test $(systemctl show macrod-enroll.service --property=Result --value) = success")
          updated.succeed("test $(systemctl show macrod-enroll.service --property=NRestarts --value) = 0")
          updated.succeed("journalctl -u macrod-enroll.service | grep -F 'already enrolled'")
          updated.fail("journalctl -b -u macrod-enroll.service | grep -F 'macrod-enroll: '")
          updated.succeed("systemctl cat docker.service | grep -o -- '--config-file=[^ ]*' | cut -d= -f2 | xargs jq --exit-status '.\"data-root\" == \"/home/.system/docker\"'")

      with subtest("in agent mode macro has no sudo or docker"):
          agent.wait_for_unit("multi-user.target")
          groups = agent.succeed("id -nG macro").split()
          assert "docker" not in groups and "wheel" not in groups, groups
          agent.fail("su - macro -c 'sudo -n true'")
          agent.fail("su - macro -c 'docker info'")

      with subtest("an agent image has the agent's inbox from boot"):
          # Its role is the image's, as on a Docker computer: no restore
          # decides it.
          agent.succeed("stat -c '%U %G %a' /run/macro-agent-inbox | grep -x 'macro macro 700'")
          # One unit per call: with several, is-active succeeds when any is active.
          agent.succeed("systemctl is-active --quiet macro-agent.target")
          agent.succeed("systemctl is-active --quiet macro-agent-apply.path")

      with subtest("the agent does not run without an agent environment"):
          agent.succeed("systemctl is-active --quiet macro-agent.path")
          agent.fail("systemctl is-active --quiet macro-agent.service")
          agent.succeed("[ $(systemctl show macro-agent.service --property=ConditionResult --value) = no ]")

      # As a process on the agent's desktop: in its units' view of the files
      # (only :1 in /tmp), with macro's uid, the agent's group and environment.
      agent.wait_for_unit("macro-agent-display.service")
      display_pid = agent.succeed("systemctl show macro-agent-display.service --property=MainPID --value").strip()
      sandboxed = "setpriv --reuid=macro --regid=macro-agent --clear-groups env HOME=/home/macro/agent DISPLAY=:1 XDG_RUNTIME_DIR=/run/macro-agent DBUS_SESSION_BUS_ADDRESS=unix:path=/run/macro-agent/bus PULSE_SERVER=unix:/run/macro-agent/pulse/native"
      on_desktop = f"nsenter -t {display_pid} -m -- {sandboxed}"

      with subtest("the agent's browser runs on its desktop, DevTools on loopback only"):
          port = 9223
          agent.wait_for_open_port(port)
          agent.succeed(f"curl --fail http://127.0.0.1:{port}/json/version")
          listeners = agent.succeed(f"ss -ltnH 'sport = :{port}'")
          assert all(line.split()[3].startswith("127.0.0.1:") for line in listeners.splitlines()), listeners
          agent.wait_until_succeeds("test -d /home/macro/agent/browser/Default")
          agent.succeed("[ $(stat -c %U /home/macro/agent/browser) = macro ]")

      with subtest("the agent's virtual sink and its monitor source exist"):
          pactl = f"{on_desktop} ${pkgs.pulseaudio}/bin/pactl list short"
          agent.wait_until_succeeds(f"{pactl} sinks | grep -w agent")
          agent.succeed(f"{pactl} sources | grep -w agent.monitor")

      with subtest("a call can capture the agent's desktop and sound"):
          agent.succeed(f"{on_desktop} sh -c '${pkgs.ffmpeg-full}/bin/ffmpeg -loglevel error -f x11grab -video_size 1920x1080 -i :1 -frames:v 1 /tmp/frame.png && test -s /tmp/frame.png'")
          # parec's default fragment is about 2 s; ask for small ones.
          sound = agent.succeed(f"{on_desktop} sh -c 'timeout 5 ${pkgs.pulseaudio}/bin/parec -d @DEFAULT_MONITOR@ --raw --latency-msec=50 | head -c 4096 | wc -c' || true").strip()
          assert int(sound) == 4096, sound

      with subtest("the agent's clipboard round-trips on its desktop"):
          xclip = "${pkgs.lib.getExe pkgs.xclip}"
          agent.succeed(f"{on_desktop} sh -c 'printf clip-test | {xclip} -selection clipboard -loops 1' >/dev/null 2>&1 &")
          agent.wait_until_succeeds(f"[ \"$({on_desktop} {xclip} -selection clipboard -o)\" = clip-test ]")

      with subtest("computer use sees and captures the agent's desktop"):
          agent.wait_for_open_port(5901)
          agent.wait_for_unit("macro-agent-openbox.service")
          servers = "${pkgs.writeText "mcp-servers.json" (builtins.toJSON nodes.agent.macro.box.agent.mcpServers)}"
          # The AT-SPI bus says accessibility is on, so every app on the desktop
          # exposes its tree.
          agent.wait_until_succeeds(f"{on_desktop} ${pkgs.systemd}/bin/busctl --user get-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled | grep -Fx 'b true'")
          # Chromium's AT-SPI tree appears a few seconds after its window.
          size = agent.wait_until_succeeds(f"{on_desktop} ${pkgs.python3}/bin/python3 ${./files/test-computer-use.py} {servers}", timeout=120).strip()
          assert int(size) > 1000, size

      with subtest("the agent rejects a repo URL with credentials"):
          agent.succeed(
              "mkdir -p /srv/git && git init --quiet --bare -b main /srv/git/repo.git"
              + " && cp -r ${starterAgent} /tmp/seed && chmod -R u+w /tmp/seed"
              # What bin/setup writes: without it the template's own commit
              # fails to start, and those failed boots would count toward the
              # rollback the test triggers later with a broken commit.
              + " && cp /tmp/seed/agent.example.json /tmp/seed/agent.json"
              + " && git -C /tmp/seed init --quiet -b main && git -C /tmp/seed add -A"
              + " && git -C /tmp/seed -c user.name=seed -c user.email=seed@example.com commit --quiet -m seed"
              + " && git -C /tmp/seed push --quiet /srv/git/repo.git main"
          )
          agent.wait_for_open_port(8080)
          # Enrollment writes the file; the path unit starts the agent.
          agent.succeed("install -m 0600 -o macro -g macro ${credentialedAgentEnvironment} /var/lib/macrod/agent.env")
          agent.wait_until_succeeds("journalctl -u macro-agent.service | grep -F 'MACRO_REPO_URL must be an HTTP(S) URL without credentials'")
          agent.fail("test -e /home/macro/agent/workspace")
          # Rejected before git sends any request.
          agent.fail("test -e /srv/git/traceparents")

      with subtest("an environment staged in the inbox restarts the agent, which clones and runs"):
          # What macrod does with ApplyAgent, as macro: written aside, renamed in whole.
          agent.succeed("runuser -u macro -- sh -c 'umask 077 && cat ${goodAgentEnvironment} > /run/macro-agent-inbox/agent.partial && mv /run/macro-agent-inbox/agent.partial /run/macro-agent-inbox/agent.env'")
          # The previous environment had the credentialed URL.
          agent.wait_until_succeeds("grep -Fx 'MACRO_REPO_URL=\"http://127.0.0.1:8080/repo.git\"' /var/lib/macrod/agent.env")
          agent.succeed("stat -c '%U %a' /var/lib/macrod/agent.env | grep -x 'macro 600'")
          # Removed just after the install.
          agent.wait_until_succeeds("test ! -e /run/macro-agent-inbox/agent.env")
          agent.wait_until_succeeds("journalctl -u macro-agent.service | grep -F 'starting the runtime at'")
          # With muppet's maintenance hooks preloaded.
          agent.wait_until_succeeds("pgrep -u macro -f 'bun --preload [^ ]+/node_modules/@macro-inc/muppet/host/maintenance.ts /home/macro/agent/workspace/cli.ts run'")
          agent.succeed("[ $(systemctl show macro-agent.service --property=User --value) = macro ]")
          agent.succeed("[ $(stat -c %U /home/macro/agent/workspace) = macro ]")
          # The image's packages, with muppet and the SDK beside them.
          agent.succeed("[ $(readlink /home/macro/agent/workspace/node_modules) = ${nodes.agent.macro.box.agent.runtime}/node_modules ]")
          agent.succeed("test -f /home/macro/agent/workspace/node_modules/@macro-inc/sdk/dist/src/macro.js")
          agent.succeed("test -f /home/macro/agent/workspace/node_modules/@macro-inc/muppet/package.json")
          agent.succeed("test -f /home/macro/agent/workspace/node_modules/@macro-inc/observability/src/core.ts")
          git = "git -c safe.directory=/home/macro/agent/workspace -C /home/macro/agent/workspace"
          agent.succeed(f"[ \"$({git} config user.email)\" = ada@example.com ] && [ \"$({git} config user.name)\" = Ada ]")
          agent.fail("grep -rF test-token /home/macro/agent/workspace/.git/config")
          # The helper answers only for the agent's repo.
          helper = agent.succeed(f"{git} config --get-all credential.helper | tail -n 1").strip()
          program, credentials = helper.removeprefix("!").split(" ")
          assert credentials == "/run/credentials/macro-agent.service/agent.env", credentials
          agent.succeed(f"printf 'protocol=http\\nhost=127.0.0.1:8080\\npath=repo.git\\n\\n' | {program} /var/lib/macrod/agent.env get | grep -Fx password=test-token")
          agent.succeed(f"[ -z \"$(printf 'protocol=http\\nhost=other.invalid\\npath=repo.git\\n\\n' | {program} /var/lib/macrod/agent.env get)\" ]")
          # agent.env is a credential, not process environment.
          pid = agent.succeed("systemctl show macro-agent.service --property=MainPID --value").strip()
          agent.fail(f"tr '\\0' '\\n' < /proc/{pid}/environ | grep -F MACRO_API_KEY")
          agent.succeed(f"tr '\\0' '\\n' < /proc/{pid}/environ | grep -Fx MUPPET_CREDENTIALS_FILE=/run/credentials/macro-agent.service/agent.env")
          agent.succeed(f"nsenter -t {pid} -m -- test -r /run/credentials/macro-agent.service/agent.env")

      with subtest("claude in the agent's unit uses harnessd's sign-in when there is one"):
          sign_in = "${nodes.agent.macro.box.harnessd.stateDirectory}/claude"
          agent.succeed(f"tr '\\0' '\\n' < /proc/{pid}/environ | grep -Fx HARNESSD_STATE_DIRECTORY={sign_in}")
          # As the runtime starts it: as macro, in the unit's view of the files.
          as_agent = f"nsenter -t {pid} -m -- setpriv --reuid=macro --regid=macro-agent --clear-groups"
          claude = f"{as_agent} env ANTHROPIC_BASE_URL=http://gateway.invalid /run/current-system/sw/bin/claude"
          # No sign-in: the gateway environment passes through.
          env = agent.succeed(claude)
          assert "ANTHROPIC_BASE_URL=http://gateway.invalid" in env, env
          assert "CLAUDE_CODE_OAUTH_TOKEN" not in env, env
          # The directory the unit binds is harnessd's: it (as macro) writes
          # the sign-in there, atomically.
          agent.succeed(f"[ \"$(stat -c '%U:%G %a' {sign_in})\" = 'macro:macro 700' ]")
          agent.succeed(f"su macro -s /bin/sh -c 'umask 077 && echo {{\\\"token\\\":\\\"test-oauth-token\\\"}} > {sign_in}/.credential.json.tmp && mv {sign_in}/.credential.json.tmp {sign_in}/credential.json'")
          env = agent.succeed(claude)
          assert "CLAUDE_CODE_OAUTH_TOKEN=test-oauth-token" in env, env
          assert "ANTHROPIC_BASE_URL" not in env, env
          # Bound read-only: the agent can't replace the sign-in.
          agent.fail(f"{as_agent} touch {sign_in}/credential.json")
          agent.succeed(f"rm {sign_in}/credential.json")

      with subtest("the agent and its desktop can't reach macro's session, desktop or files"):
          # Its browser restarted with the agent environment.
          agent.wait_for_open_port(9223)
          # The units macro's own sessions use: its Xvnc :0 and its Chromium.
          agent.wait_for_open_port(5900)
          agent.wait_for_open_port(9222)
          agent.succeed("su - macro -c 'curl --fail --silent http://127.0.0.1:9222/json/version'")
          print(agent.succeed("ss -ltnH '( sport = :5900 or sport = :9222 )'"))
          agent.succeed("su - macro -c 'mkdir -p ~/.macrod && echo macrod-secret > ~/.macrod/escape-probe'")
          openbox = agent.succeed("systemctl show macro-agent-openbox.service --property=MainPID --value").strip()
          # The agent's unit, and what Openbox's menu would start.
          for name, target in [("agent", pid), ("openbox", openbox)]:
              inside = f"nsenter -t {target} -m -- {sandboxed}"
              agent.succeed(f"grep -F macro-agent.slice /proc/{target}/cgroup")
              # macro's user manager and session bus aren't in its view.
              agent.fail(f"{inside} ${pkgs.systemd}/bin/systemd-run --user --pipe --wait true")
              agent.fail(f"{inside} test -e /run/user/1000/bus")
              agent.fail(f"{inside} test -e /home/macro/.macrod/escape-probe")
              # macro's display, by socket or VNC, and its DevTools.
              status, refused = agent.execute(f"{inside} {xclip} -display :0 -o 2>&1")
              assert status != 0 and "open display" in refused, refused
              for host in ("127.0.0.1", "::1"):
                  for port in (5900, 9222):
                      agent.fail(f"{inside} ${pkgs.bash}/bin/bash -c 'exec 3<>/dev/tcp/{host}/{port}'")
              # Its own desktop and browser.
              for port in (5901, 9223):
                  agent.succeed(f"{inside} ${pkgs.bash}/bin/bash -c 'exec 3<>/dev/tcp/127.0.0.1/{port}'")
          # Its browser can't open macro's files or DevTools either.
          browse = "${pkgs.bun}/bin/bun ${./files/test-browser-escape.ts}"
          assert "macrod-secret" not in agent.succeed(f"{browse} file:///home/macro/.macrod/escape-probe")
          assert "webSocketDebuggerUrl" not in agent.succeed(f"{browse} http://127.0.0.1:9222/json/list")
          assert "Browser" in agent.succeed(f"{browse} http://127.0.0.1:9223/json/version")

      with subtest("repeated failed boots roll the workspace back to last-good"):
          # Stopped while the test edits its workspace: a running agent commits
          # there itself (its paced committer), and the two raced for git's
          # index lock.
          agent.succeed("systemctl stop macro-agent.service")
          # KillMode=process leaves the agent's children running: wait out a
          # git its committer had already started.
          agent.wait_until_fails("pgrep -u macro -x git", timeout=60)
          good = agent.succeed(f"{git} rev-parse HEAD").strip()
          agent.succeed(f"echo {good} > /home/macro/agent/state/last-good && chown macro:macro /home/macro/agent/state/last-good")
          # A broken self-edit: it records what the agent can reach from inside
          # its unit, then fails to boot.
          agent.succeed("su - macro -c 'touch ~/work/secret'")
          agent.succeed(
              "su - macro -c 'cp ${./files/test-agent-probe.ts} /home/macro/agent/workspace/cli.ts"
              + " && git -C /home/macro/agent/workspace -c user.name=t -c user.email=t@example.com commit --quiet -am broken'"
          )
          bad = agent.succeed(f"{git} rev-parse HEAD").strip()
          assert bad != good
          agent.succeed("systemctl start macro-agent.service")
          # last-good's tree, committed on top of the broken head.
          agent.wait_until_succeeds(f"[ $({git} rev-parse HEAD^{{tree}}) = $({git} rev-parse {good}^{{tree}}) ]", timeout=180)
          agent.succeed(f"[ $({git} rev-parse HEAD^) = {bad} ]")
          agent.succeed("journalctl -u macro-agent.service | grep -F 'rolling back from'")

      with subtest("inside its unit the agent has no root, docker, credentials in env or other homes"):
          probe = json.loads(agent.succeed("cat /home/macro/agent/probe.json"))
          assert probe["sudo"] != 0, probe
          assert probe["docker"] != 0, probe
          assert probe["noNewPrivileges"], probe
          assert not probe["otherHome"], probe
          assert probe["apiKeyInEnvironment"] is False, probe
          assert probe["credentialsReadable"], probe
          # 1: bwrap ran (user namespaces work in the unit) and the file was hidden.
          assert probe["credentialsInChildren"] == 1, probe

      with subtest("the restart marker restarts the agent"):
          before = agent.succeed("systemctl show macro-agent.service --property=InvocationID --value").strip()
          agent.succeed("su - macro -c 'touch /home/macro/agent/.restart'")
          agent.wait_until_succeeds(f"[ $(systemctl show macro-agent.service --property=InvocationID --value) != {before} ]")

      # The browser's journal since it last started, the lease's, and what
      # the stand-in Macro was told.
      current_browser = "journalctl -o cat _SYSTEMD_INVOCATION_ID=$(systemctl show -P InvocationID macro-agent-browser.service)"
      lease = "journalctl -o cat -u macro-agent-browser-lease.service"
      told = "journalctl -o cat -u test-macro.service"
      renewals = f"{told} | grep -c '^renew '"
      invocation = "systemctl show macro-agent-browser.service --property=InvocationID --value"
      devtools = "curl --fail --silent http://127.0.0.1:9223/json/version"
      tunnels = "journalctl -o cat -u test-pool.service -u test-pool-other.service | grep -c 'tunnel site.test' || true"

      # The browser is up, browsing directly: its first tab says why, it has
      # no proxy and no forwarder, and a site loads without a pool.
      def browsing_directly(why):
          agent.wait_until_succeeds(devtools, timeout=120)
          agent.wait_until_succeeds(f"curl --fail --silent http://127.0.0.1:9223/json/list | grep -F 'Browsing directly: {why}'", timeout=60)
          browser = agent.succeed("systemctl show macro-agent-browser.service --property=MainPID --value").strip()
          agent.succeed(f"tr '\\0' ' ' < /proc/{browser}/cmdline | grep -F -- '--lang=en-US --accept-lang=en-US,en'")
          agent.fail(f"tr '\\0' ' ' < /proc/{browser}/cmdline | grep -F -- --proxy-server")
          agent.fail("pgrep -x gost")
          before = int(agent.succeed(tunnels).strip())
          page = agent.succeed(f"{browse} http://site.test:8091/")
          assert " en-US" in page and "Europe/Berlin" not in page, page
          agent.succeed(f"[ $({tunnels}) -eq {before} ]")

      # Back on a residential IP: the site goes through pool <port>.
      def browsing_residential(port):
          agent.wait_until_succeeds(f"{current_browser} | grep -F 'browser network: residential (DE), pool reachable'", timeout=120)
          agent.wait_until_succeeds(devtools, timeout=120)
          before = int(agent.succeed(f"journalctl -o cat -u test-pool.service -u test-pool-other.service | grep -c 'pool {port} tunnel site.test' || true").strip())
          assert "where: Europe/Berlin de" in agent.succeed(f"{browse} http://site.test:8091/")
          agent.succeed(f"[ $(journalctl -o cat -u test-pool.service -u test-pool-other.service | grep -c 'pool {port} tunnel site.test') -gt {before} ]")

      with subtest("Macro answering direct starts the browser direct, in en-US, without the pool"):
          # Macro had no residential IP for the agent when agent.env arrived.
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct (no residential IP)'")
          agent.succeed("journalctl -u macro-agent-browser-network.service | grep -F 'browser network: direct (noResidentialIp)'")
          browsing_directly("no residential IP free")
          agent.succeed(f"{told} | grep -F 'page site.test:8091/'")
          agent.fail("journalctl -u test-pool.service -u test-pool-other.service | grep -F tunnel")
          # The lease renews, naming no proxy and no fallback.
          agent.wait_until_succeeds(f"{told} | grep -F 'renew None None fallback=None: kept'")

      with subtest("agent.env arriving reads a residential lease: the site goes through the pool, Macro's hosts don't"):
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 1} /run/test-browser-network.json")
          # Re-enrollment rewrites agent.env, which reads the setting again
          # and restarts the browser.
          agent.succeed("install -m 0600 -o macro -g macro ${goodAgentEnvironment} /var/lib/macrod/agent.env")
          browsing_residential(3128)
          agent.succeed("stat -c '%U %a' /run/macro-agent/browser-network.json | grep -x 'macro 600'")
          assert "where:" in agent.succeed(f"{browse} http://macro.test:8091/")
          agent.succeed(f"{told} | grep -F 'page macro.test:8091/'")
          agent.fail("journalctl -u test-pool.service | grep -F macro.test")
          agent.fail("journalctl -u test-pool.service | grep -F refused")
          # Renewed with the lease's generation.
          agent.succeed("grep -F '\"generation\":1,' /run/macro-agent/browser-network.json")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 1 fallback=None: kept'")
          # The pool's password is in no process's arguments and no log.
          # (The bracket keeps grep's own arguments from matching.)
          agent.fail("grep -l 'pool-pas[s]' /proc/[0-9]*/cmdline")
          agent.fail("journalctl -b | grep 'pool-pas[s]'")

      with subtest("a lease Macro moves to another proxy switches at once, busy or not"):
          agent.succeed("runuser -u macro -- sh -c 'mkdir -p /run/macro-agent/browser-busy && touch /run/macro-agent/browser-busy/test-job'")
          before = agent.succeed(invocation).strip()
          agent.succeed("install -m 0644 ${residentialNetwork proxyB 3130 2} /run/test-browser-network.json")
          agent.succeed("echo changed > /run/test-browser-network-renew")
          agent.wait_until_succeeds(f"{lease} | grep -Fx 'browser network: switching to another residential IP'")
          # The old browser said the same; wait for the new one.
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          browsing_residential(3130)
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyB} 2 fallback=None: kept'")
          agent.succeed("rm /run/macro-agent/browser-busy/test-job")

      with subtest("a residential lease Macro takes back switches the browser to direct at once"):
          agent.succeed("rm /run/test-browser-network.json")
          agent.succeed("echo none > /run/test-browser-network-renew")
          agent.wait_until_succeeds(f"{lease} | grep -Fx 'browser network: switching to direct (no residential IP)'")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct (no residential IP)'")
          browsing_directly("no residential IP free")
          # The forwarder's config, with the proxy's credentials, went with it.
          agent.fail("test -e /run/macro-agent/browser-forwarder.json")
          agent.succeed("rm /run/test-browser-network-renew")

      with subtest("while direct, a residential IP Macro leases waits for the browser to be quiet"):
          agent.succeed("runuser -u macro -- sh -c 'mkdir -p /run/macro-agent/browser-busy && touch /run/macro-agent/browser-busy/test-job'")
          direct = agent.succeed(invocation).strip()
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 3} /run/test-browser-network.json")
          agent.succeed("echo changed > /run/test-browser-network-renew")
          agent.wait_until_succeeds(f"{lease} | grep -Fx 'browser network: switching to residential when the browser is quiet'")
          # It keeps renewing while it waits, and the browser stays as it is.
          waiting = int(agent.succeed(renewals).strip())
          agent.wait_until_succeeds(f"[ $({renewals}) -ge {waiting + 2} ]")
          agent.succeed(f"[ $({invocation}) = {direct} ]")
          agent.fail(f"{lease} | grep -Fx 'browser network: switching to residential'")
          # The job ends: the browser switches.
          agent.succeed("rm /run/macro-agent/browser-busy/test-job")
          agent.wait_until_succeeds(f"{lease} | grep -Fx 'browser network: switching to residential'")
          browsing_residential(3128)

      with subtest("a pool that stops mid-session falls back to direct, is reported, and is tried again"):
          # On proxy A (generation 3) through pool 3128; Macro keeps it.
          before = agent.succeed(invocation).strip()
          agent.succeed("systemctl stop test-pool.service")
          agent.wait_until_succeeds(f"{lease} | grep -F 'browser network: the proxy stopped working (' | grep -F 'browsing directly'")
          agent.wait_until_succeeds(f"{told} | grep -F 'failed ${proxyA} 3 probeFailed'")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds(f"{current_browser} | grep -F 'browser network: direct fallback reason=probeFailed failure='")
          browsing_directly("the residential proxy failed")
          # Macro hears the fallback with every renewal, still naming the lease.
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 3 fallback=probeFailed: kept'")
          # The pool is back: after the retry interval, at a quiet point,
          # the browser goes back to it.
          agent.succeed("systemctl start test-pool.service")
          agent.wait_until_succeeds(f"{lease} | grep -Fx 'browser network: trying the residential IP again'", timeout=60)
          browsing_residential(3128)
          agent.fail("test -e /run/macro-agent/browser-network-fallback")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 3 fallback=None: kept'")

      with subtest("a leased proxy whose pool is unreachable starts the browser direct, and Macro's next lease brings it back"):
          agent.succeed("install -m 0644 ${residentialNetwork proxyC 3129 5} /run/test-browser-network.json")
          agent.succeed("echo changed > /run/test-browser-network-renew")
          agent.wait_until_succeeds(f"{current_browser} | grep -F 'browser network: direct fallback reason=probeFailed failure='", timeout=120)
          browsing_directly("the residential proxy failed")
          agent.wait_until_succeeds(f"{told} | grep -F 'failed ${proxyC} 5 probeFailed'")
          agent.wait_until_succeeds(f"{lease} | grep -F 'browser network: reported proxy ${proxyC} failing (probeFailed)'")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyC} 5 fallback=probeFailed: kept'")
          # Macro moves the lease to a proxy that works.
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 6} /run/test-browser-network.json")
          agent.succeed("echo changed > /run/test-browser-network-renew")
          browsing_residential(3128)
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 6 fallback=None: kept'")

      with subtest("a forwarder that exits restarts the browser direct, is reported, and is tried again"):
          before = agent.succeed(invocation).strip()
          agent.succeed("pkill -KILL -x gost")
          agent.wait_until_succeeds("journalctl -o cat -u macro-agent-browser.service | grep -F 'browser network: the proxy forwarder exited; restarting the browser directly'")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct fallback reason=forwarderExited failure=exited'", timeout=60)
          browsing_directly("the proxy forwarder stopped")
          agent.wait_until_succeeds(f"{told} | grep -F 'failed ${proxyA} 6 forwarderExited'")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 6 fallback=forwarderExited: kept'")
          agent.wait_until_succeeds(f"{lease} | grep -Fx 'browser network: trying the residential IP again'", timeout=60)
          browsing_residential(3128)

      with subtest("Macro unreachable for the read starts the browser direct, and its answer brings it back"):
          agent.succeed("touch /run/test-browser-network-down")
          before = agent.succeed(invocation).strip()
          agent.succeed("install -m 0600 -o macro -g macro ${goodAgentEnvironment} /var/lib/macrod/agent.env")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds("journalctl -u macro-agent-browser-network.service | grep -F 'browser network: Macro answered 503 for the browser network; browsing directly until Macro answers'")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct fallback reason=unreachable failure=status'")
          browsing_directly("Macro unreachable")
          agent.wait_until_succeeds(f"{lease} | grep -F 'Macro answered 503 to the lease renewal'")
          # Macro answers again: told in the first renewal that gets through.
          agent.succeed("rm /run/test-browser-network-down")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew None None fallback=unreachable: kept'")
          agent.wait_until_succeeds(f"{lease} | grep -Fx 'browser network: Macro answers again; reading the network again'")
          browsing_residential(3128)

      with subtest("a read that can't start, and a switch whose apply fails, still leave the browser up"):
          # Past systemd's credential size limit: LoadCredential fails, so the
          # read never runs; the pending mark leaves no earlier setting.
          retries = "journalctl -u macro-agent-browser-network-restart.service | grep -cF \"couldn't apply the browser network; trying again\" || true"
          tries = int(agent.succeed(retries).strip())
          agent.succeed("cp ${goodAgentEnvironment} /tmp/agent.env && head -c 2000000 /dev/zero | tr '\\0' '#' >> /tmp/agent.env && echo >> /tmp/agent.env")
          agent.succeed("install -m 0600 -o macro -g macro /tmp/agent.env /var/lib/macrod/agent.env")
          agent.wait_until_succeeds("systemctl show macro-agent-browser-network.service --property=Result --value | grep -vx success")
          agent.succeed("grep -F pending /run/macro-agent/browser-network.json")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct fallback reason=unreachable failure=setting'", timeout=60)
          browsing_directly("Macro unreachable")
          # A switch asked for meanwhile fails with the read, and is retried.
          agent.succeed("runuser -u macro -- sh -c 'echo test > /run/macro-agent/browser-network-switch'")
          agent.wait_until_succeeds(f"[ $({retries}) -ge {tries + 2} ]", timeout=60)
          agent.succeed("install -m 0600 -o macro -g macro ${goodAgentEnvironment} /var/lib/macrod/agent.env")
          agent.wait_until_succeeds("! test -e /run/macro-agent/browser-network-switch -o -e /run/macro-agent/browser-network-switch.applying", timeout=60)
          browsing_residential(3128)

      with subtest("a link the agent plants where the setting is staged is never written through"):
          # macro owns /run/macro-agent: a link where the mark is staged must
          # not reach a file macro can't write; it is removed, and the browser starts.
          before = agent.succeed(invocation).strip()
          agent.succeed("runuser -u macro -- ln -sf /etc/macro-box-mark-target /run/macro-agent/browser-network.json.partial")
          agent.succeed("install -m 0600 -o macro -g macro ${goodAgentEnvironment} /var/lib/macrod/agent.env")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.succeed("[ \"$(systemctl show macro-agent-browser-pending.service --property=Result --value)\" = success ]")
          agent.fail("test -e /etc/macro-box-mark-target")
          browsing_residential(3128)

      with subtest("with an agent, root's check browses directly on a missing, linked or foreign setting, and a crash reads it again"):
          check = agent.succeed("systemctl show macro-agent-browser.service --property=ExecStartPre --value | grep -o '/nix/store/[^ ;]*/bin/agent-browser-check' | head -n 1").strip()
          verdict = f"{check} /var/lib/macrod/agent.env /run/macro-agent/browser-network.json /run/test-browser-verdict 2>&1"
          agent.succeed(verdict)
          agent.succeed("grep -x agent /run/test-browser-verdict")
          for break_it in [
              "rm /run/macro-agent/browser-network.json",
              "runuser -u macro -- sh -c 'cp /run/macro-agent/browser-network.json /run/macro-agent/elsewhere.json && ln -sfn elsewhere.json /run/macro-agent/browser-network.json'",
              "cp /run/macro-agent/browser-network.json /tmp/root-owned.json && mv -f /tmp/root-owned.json /run/macro-agent/browser-network.json",
          ]:
              agent.wait_until_succeeds(devtools, timeout=120)
              agent.succeed(break_it)
              said = agent.succeed(verdict)
              assert "the agent's browser network setting is missing, pending or invalid; it browses directly" in said, said
              agent.succeed("grep -x unreachable /run/test-browser-verdict")
              # systemd's restart of a crashed browser restarts the units
              # that are PartOf it: the setting is marked and read again.
              agent.succeed("systemctl kill --signal=KILL macro-agent-browser.service")
              agent.wait_until_succeeds("test -f /run/macro-agent/browser-network.json -a ! -L /run/macro-agent/browser-network.json", timeout=120)
              agent.wait_until_succeeds("[ $(stat -c %U /run/macro-agent/browser-network.json) = macro ]", timeout=120)
              agent.wait_until_succeeds(devtools, timeout=120)
          agent.succeed("rm -f /run/macro-agent/elsewhere.json")

      with subtest("a lease Macro can't renew past the local expiry falls back to direct, still naming the lease"):
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 7} /run/test-browser-network.json")
          agent.succeed("install -m 0600 -o macro -g macro ${goodAgentEnvironment} /var/lib/macrod/agent.env")
          browsing_residential(3128)
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 7 fallback=None: kept'")
          # Macro unreachable for the lease, while the pool still works.
          agent.succeed("touch /run/test-browser-network-down")
          agent.wait_until_succeeds(f"{lease} | grep -F 'browser network: no lease renewal for ' | grep -F 'browsing directly'", timeout=60)
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct fallback reason=unreachable failure=status'", timeout=60)
          browsing_directly("Macro unreachable")
          # Macro answers again: told the lease it fell back from, and back on it.
          agent.succeed("rm /run/test-browser-network-down")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 7 fallback=unreachable: kept'")
          browsing_residential(3128)
          agent.fail("test -e /run/macro-agent/browser-network-fallback")

      with subtest("after the computer sleeps past the local expiry, the lease renews before anything else"):
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 7 fallback=None: kept'")
          before = agent.succeed(invocation).strip()
          renewed = f"{told} | grep -cF 'renew ${proxyA} 7 fallback=None: kept' || true"
          count = int(agent.succeed(renewed).strip())
          woke = f"{lease} | grep -cE '^browser network: [0-9]{{4}}s since the last renewal; renewing now$' || true"
          wakes = int(agent.succeed(woke).strip())
          agent.succeed("date -s '+30 min'")
          agent.wait_until_succeeds(f"[ $({woke}) -gt {wakes} ]")
          agent.wait_until_succeeds(f"[ $({renewed}) -gt {count} ]")
          # Macro kept the lease: the browser stays as it is.
          agent.succeed(f"[ $({invocation}) = {before} ]")
          agent.succeed(devtools)

      with subtest("removing the agent environment stops the agent"):
          agent.succeed("rm /var/lib/macrod/agent.env")
          agent.wait_until_fails("systemctl is-active --quiet macro-agent.service")
          # No agent, no setting: its browser runs direct again.
          agent.wait_until_succeeds("curl --fail --silent http://127.0.0.1:9223/json/version")
          agent.fail("test -e /run/macro-agent/browser-network.json")
          agent.fail("test -e /run/macro-agent/browser-forwarder.json")
          agent.fail("test -e /run/macro-agent/browser-network-fallback")
          agent.fail(f"{current_browser} | grep -F 'browser network:'")
          # No journal of the browser network names Macro's hosts or a pool,
          # and none has the pool's password.
          agent.fail("journalctl -b -u 'macro-agent-browser*' | grep -E 'gateway\\.test|harness\\.test|127\\.0\\.0\\.1:31(28|29|30)'")
          agent.fail("journalctl -b | grep 'pool-pas[s]'")
          # No agent, no lease.
          agent.fail("systemctl is-active --quiet macro-agent-browser-lease.service")
          agent.shutdown()

      with subtest("enrollment and macrod connect without waiting for network-online"):
          # Not multi-user.target: it waits for units ordered after network-online.
          enrolled.wait_until_succeeds("journalctl -u fake-macro -o cat | grep -F 'runtime ws'")
          enrolled.succeed("journalctl -u fake-macro -o cat | grep -F 'claim /dss/harness-pairings/00000000-0000-0000-0000-00000000000a/claim'")
          enrolled.fail("systemctl is-active --quiet network-online.target")
          for unit in ["macrod-enroll.service", "macrod.service"]:
              ordering = enrolled.succeed(f"systemctl show {unit} --property=After,Wants --value")
              assert "network-online.target" not in ordering, f"{unit}: {ordering}"
          enrolled.succeed("[ \"$(sed -n 2p /var/lib/macrod/enrolled)\" = 1 ]")

      with subtest("a person's computer refuses an agent environment"):
          enrolled.wait_until_succeeds("journalctl -u fake-macro -o cat | grep -F 'sent applyAgent'")
          enrolled.wait_until_succeeds("journalctl -u macrod.service -o cat | grep -F '/run/macro-agent-inbox is absent: this computer runs no agent'")
          enrolled.fail("test -e /run/macro-agent-inbox")
          enrolled.fail("test -e /var/lib/macrod/agent.env")
          print(enrolled.succeed("journalctl -b -o short-monotonic -u fake-macro"))
    '';
}
