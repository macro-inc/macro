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
  # The teammate guest daemon, which an agent's computer runs.
  teammateGuest,
  # This tree's agent runtime, so the test runs today's teammate on today's
  # starter. The image carries none: the test selects it as the daemon's
  # `runtime.install` would.
  runtime,
}:
let
  runtimeVersion = "0123456789abcdef0123456789abcdef01234567";
  runtimeBundle = pkgs.runCommand "macro-agent-runtime-bundle" { } ''
    mkdir $out
    for entry in ${runtime}/*; do
      ln -s "$entry" $out/
    done
    echo ${runtimeVersion}:test > $out/identity
  '';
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
  # A fake agent environment as the harness issues it (systemd's quoted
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
      OVERRIDE_AGENT_HARNESS_EGRESS_URL="http://harness.test:8091/egress"
      OVERRIDE_SCHEDULED_ACTION_SERVICE_URL="http://127.0.0.1:9"
      OVERRIDE_MCP_SERVICE_URL="http://127.0.0.1:9"
      OVERRIDE_CONNECTION_GATEWAY_WEBSOCKET_URL="ws://127.0.0.1:9"
      ANTHROPIC_BASE_URL="http://127.0.0.1:9/anthropic"
      ANTHROPIC_AUTH_TOKEN="test-gateway-token"
      MACRO_REPO_URL="${repoUrl}"
      MACRO_REPO_TOKEN="test-token"
      MACRO_AGENT_USER_ID="macro|ada@example.com"
      MACRO_AGENT_NAME="Ada"
      MACRO_BROWSER_NETWORK_KEY="mbn_test"
    '';
  # What the service would send an agent's computer, sent to a person's.
  refusedAgentEnvironment = pkgs.writeText "agent-environment.json" (
    builtins.toJSON { MACRO_AGENT_NAME = "Refused"; }
  );
  goodAgentEnvironment = agentEnvironment "http://127.0.0.1:8080/repo.git";
  # The residential network the stand-in Macro answers, as the agent harness
  # service fills it: the leased proxy `proxyId` on the stand-in pool at `poolPort`,
  # its lease `generation`, Macro's own host bypassed.
  residentialSetting = proxyId: poolPort: generation: {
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
  };
  residentialNetwork =
    proxyId: poolPort: generation:
    pkgs.writeText "browser-network.json" (
      builtins.toJSON (residentialSetting proxyId poolPort generation)
    );
  # A lease in another country, as `residentialNetwork`.
  foreignNetwork =
    proxyId: poolPort: generation:
    pkgs.writeText "browser-network.json" (
      builtins.toJSON (
        residentialSetting proxyId poolPort generation
        // {
          country = "FR";
          timeZone = "Europe/Paris";
          locale = "fr-FR";
        }
      )
    );
  # One Macro should never send: no bypass list.
  malformedNetwork = pkgs.writeText "browser-network.json" (
    builtins.toJSON (builtins.removeAttrs (residentialSetting proxyB 3130 7) [ "bypass" ])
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
      agent.guest.package = teammateGuest;
      agentMode = true;
      dataDisk = null;
      # The guest's interactive tools are incidental to this node's checks.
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
    # The browser network's rhythm, seconds instead of minutes; the busy
    # marker's staleness and limit stay as they ship.
    systemd.services.macro-agent-browser-net.environment = {
      RESIDENTIAL_SECONDS = pkgs.lib.mkForce "4";
      DIRECT_SECONDS = pkgs.lib.mkForce "3";
      LEASE_EXPIRY_SECONDS = pkgs.lib.mkForce "12";
      RESIDENTIAL_RETRY_SECONDS = pkgs.lib.mkForce "30";
      FETCH_BACKOFF_SECONDS = pkgs.lib.mkForce "6";
      POLL_SECONDS = pkgs.lib.mkForce "1";
    };
    systemd.services.macro-agent-browser-switch.environment = {
      BUSY_POLL_SECONDS = pkgs.lib.mkForce "1";
      BUSY_DIRECT_LIMIT_SECONDS = pkgs.lib.mkForce "5";
      SWITCH_WAIT_SECONDS = pkgs.lib.mkForce "20";
    };
    systemd.services.macro-agent-browser-network-restart.serviceConfig.RestartSec = pkgs.lib.mkForce 5;
    systemd.services.macro-agent-browser-restart.serviceConfig.RestartSec = pkgs.lib.mkForce 5;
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
        environment = "local";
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

      with subtest("a person's image has no teammate guest daemon"):
          machine.fail("systemctl cat teammate-guest.service")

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

      with subtest("an agent image runs the teammate guest daemon, never macrod"):
          # Its role is the image's, as on a Docker computer: no restore
          # decides it. One unit per call: with several, is-active succeeds
          # when any is active.
          agent.succeed("systemctl is-active --quiet macro-agent.target")
          agent.wait_for_unit("teammate-guest.service")
          # The host's enrollment restart names macrod's units on every
          # computer: here they skip themselves.
          for unit in ["macrod-enroll.service", "macrod.service", "harnessd.service"]:
              agent.succeed(f"systemctl start {unit}")
              agent.fail(f"systemctl is-active --quiet {unit}")
          # Restarts and the runtime transaction's switch share a lock only root reaches.
          agent.succeed("stat -c '%U %G %a' /run/macro-agent-restart | grep -x 'root root 700'")
          # The daemon's first start recorded this image; the image carries
          # no runtime, so none is selected.
          agent.wait_until_succeeds("test -e /home/.macro-agent-runtime/image-system")
          agent.fail("test -e /home/.macro-agent-runtime/current")

      # What `agent.deliver` writes: the browser network's file (root's, with
      # the computer's key) first, then agent.env without the key. Always
      # rewritten here, as the daemon writes a changed environment.
      def deliver(environment):
          agent.succeed(
              "grep -E '^(MACRO_BROWSER_NETWORK_KEY|OVERRIDE_AGENT_HARNESS_SERVICE_URL|MACRO_GATEWAY|OVERRIDE_AGENT_HARNESS_EGRESS_URL|MACRO_API_KEY)=' "
              + f"{environment} > /var/lib/macrod/browser-network.env.staged"
              + " && chmod 0600 /var/lib/macrod/browser-network.env.staged"
              + " && mv /var/lib/macrod/browser-network.env.staged /var/lib/macrod/browser-network.env"
          )
          agent.succeed(
              f"grep -v '^MACRO_BROWSER_NETWORK_KEY=' {environment} > /var/lib/macrod/agent.env.staged"
              + " && chown macro:macro /var/lib/macrod/agent.env.staged && chmod 0600 /var/lib/macrod/agent.env.staged"
              + " && mv /var/lib/macrod/agent.env.staged /var/lib/macrod/agent.env"
          )

      with subtest("the agent does not run without an agent environment"):
          agent.succeed("systemctl is-active --quiet macro-agent.path")
          agent.fail("systemctl is-active --quiet macro-agent.service")
          agent.succeed("[ $(systemctl show macro-agent.service --property=ConditionResult --value) = no ]")
          # The daemon's `runtime.install`, as it leaves the runtime.
          agent.succeed("ln -s ${runtimeBundle} /home/.macro-agent-runtime/${runtimeVersion} && ln -s ${runtimeVersion} /home/.macro-agent-runtime/current")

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

      with subtest("listening hears what plays on the desktop, and an idle desktop is silence"):
          import base64, math, struct
          pulse = "${pkgs.pulseaudio}/bin"
          # The listening capability's capture (behavior/capabilities/listening/context.ts):
          # the default sink's monitor as 16 kHz mono PCM16.
          capture = f"{pulse}/parec --device=@DEFAULT_MONITOR@ --raw --format=s16le --rate=16000 --channels=1 --latency-msec=100"
          def heard(seconds):
              # Half a second in, so the stream has settled; 32000 bytes a second.
              pcm = base64.b64decode(agent.succeed(f"{on_desktop} sh -c 'timeout {seconds + 3} {capture} | head -c {int((seconds + 0.5) * 32000)} | tail -c {seconds * 32000} | base64 -w0'"))
              assert len(pcm) == seconds * 32000, len(pcm)
              samples = struct.unpack(f"<{len(pcm) // 2}h", pcm)
              return math.sqrt(sum(s * s for s in samples) / len(samples))
          # Below the capability's silence gate (silenceRms, 200): no window goes to the model.
          quiet = heard(1)
          assert quiet < 200, quiet
          tone = f"${pkgs.ffmpeg-full}/bin/ffmpeg -loglevel error -f lavfi -i sine=frequency=440:duration=6 -f s16le -ar 16000 -ac 1 - | {pulse}/pacat --raw --format=s16le --rate=16000 --channels=1"
          agent.succeed(f"{on_desktop} sh -c '{tone}' >/dev/null 2>&1 &")
          agent.wait_until_succeeds(f"{on_desktop} {pulse}/pactl list short sink-inputs | grep -q .")
          # lavfi's sine is an eighth of full scale: RMS about 2900.
          loud = heard(2)
          assert loud > 1000, loud

      with subtest("while a person drives, the agent's input stops at its display's gate"):
          agent.wait_for_unit("macro-agent-xgate.service")
          xdotool = "${pkgs.lib.getExe pkgs.xdotool}"
          where = lambda: agent.succeed(f"{on_desktop} {xdotool} getmouselocation --shell").split("\n")[:2]
          agent.succeed(f"{on_desktop} {xdotool} mousemove 100 100")
          assert where() == ["X=100", "Y=100"], where()
          # The harness writes this before a take-over counts; the agent can't see it.
          agent.succeed("su - macro -s /bin/sh -c 'touch /run/macro-agent-screen/driver'")
          agent.fail(f"{on_desktop} test -e /run/macro-agent-screen/driver")
          agent.succeed("sleep 0.5")
          agent.succeed(f"{on_desktop} {xdotool} mousemove 300 300")
          assert where() == ["X=100", "Y=100"], where()
          # It still sees its screen.
          agent.succeed(f"{on_desktop} sh -c '${pkgs.ffmpeg-full}/bin/ffmpeg -loglevel error -f x11grab -video_size 1920x1080 -i :1 -frames:v 1 -y /tmp/frame-driven.png && test -s /tmp/frame-driven.png'")
          # A copy still reaches the person driving: the clipboard's owner, behind
          # the gate, answers a reader on Xvnc itself (as Xvnc's own request for
          # the person) with a sent SelectionNotify, which the gate lets through.
          xclip = "${pkgs.lib.getExe pkgs.xclip}"
          agent.succeed(f"{on_desktop} sh -c 'printf copied-while-driven | {xclip} -selection clipboard -loops 1' >/dev/null 2>&1 &")
          agent.wait_until_succeeds(f"[ \"$(timeout 5 {xclip} -display 127.0.0.1:11 -selection clipboard -o)\" = copied-while-driven ]", timeout=30)
          agent.succeed("rm /run/macro-agent-screen/driver")
          agent.succeed("sleep 0.5")
          agent.succeed(f"{on_desktop} {xdotool} mousemove 300 300")
          assert where() == ["X=300", "Y=300"], where()

      with subtest("while a person drives, the agent keeps running and its DevTools refuse input only"):
          agent.wait_for_unit("macro-agent-cdpgate.service")
          agent.wait_until_succeeds("curl --fail --silent http://127.0.0.1:9223/json/version")
          # Chromium's own port is the gate's alone.
          agent.fail(f"{on_desktop} ${pkgs.bash}/bin/bash -c 'exec 3<>/dev/tcp/127.0.0.1/9224'")
          devtools = f"{on_desktop} ${pkgs.bun}/bin/bun ${./files/test-cdpgate-calls.ts} http://127.0.0.1:9223"
          assert agent.succeed(devtools).strip() == "input=ok evaluate=ok screenshot=ok", "before a take-over"
          agent.succeed("su - macro -s /bin/sh -c 'touch /run/macro-agent-screen/driver'")
          agent.succeed("sleep 0.5")
          assert agent.succeed(devtools).strip() == "input=refused evaluate=ok screenshot=ok", "while a person drives"
          # Nothing freezes the agent: its slice isn't frozen, and its display (in it) answers.
          # A dash nests a slice (macro.slice/macro-agent.slice): ask systemd where it is.
          agent.succeed("grep -qx 'frozen 0' /sys/fs/cgroup$(systemctl show -P ControlGroup macro-agent.slice)/cgroup.events")
          agent.succeed(f"timeout 5 {on_desktop} ${pkgs.lib.getExe pkgs.xdotool} getmouselocation")
          agent.succeed("rm /run/macro-agent-screen/driver")
          agent.succeed("sleep 0.5")
          assert agent.succeed(devtools).strip() == "input=ok evaluate=ok screenshot=ok", "after the hand-back"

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
          # `agent.deliver` writes the file; the path unit starts the agent.
          agent.succeed("install -m 0600 -o macro -g macro ${credentialedAgentEnvironment} /var/lib/macrod/agent.env")
          agent.wait_until_succeeds("journalctl -u macro-agent.service | grep -F 'MACRO_REPO_URL must be an HTTP(S) URL without credentials'")
          agent.fail("test -e /home/macro/agent/workspace")
          # Rejected before git sends any request.
          agent.fail("test -e /srv/git/traceparents")

      with subtest("a delivered environment restarts the agent, which clones and runs"):
          deliver("${goodAgentEnvironment}")
          agent.succeed("stat -c '%U %a' /var/lib/macrod/agent.env | grep -x 'macro 600'")
          # The computer's browser network key never reaches agent.env: it
          # is in the browser network's own credential, root's alone.
          agent.fail("grep -F MACRO_BROWSER_NETWORK_KEY /var/lib/macrod/agent.env")
          agent.succeed("stat -c '%U %a' /var/lib/macrod/browser-network.env | grep -x 'root 600'")
          agent.succeed("grep -Fx 'MACRO_BROWSER_NETWORK_KEY=\"mbn_test\"' /var/lib/macrod/browser-network.env")
          agent.succeed("grep -Fx 'OVERRIDE_AGENT_HARNESS_SERVICE_URL=\"http://harness.test:8091\"' /var/lib/macrod/browser-network.env")
          # The agent's own key too, for the browser network's usage reports.
          agent.succeed("grep -Fx 'MACRO_API_KEY=\"mak_test\"' /var/lib/macrod/browser-network.env")
          agent.wait_until_succeeds("journalctl -u macro-agent.service | grep -F 'starting the runtime at'")
          # With muppet's maintenance hooks preloaded.
          agent.wait_until_succeeds("pgrep -u macro -f 'bun --preload [^ ]+/node_modules/@macro-inc/muppet/host/maintenance.ts /home/macro/agent/workspace/cli.ts run'")
          agent.succeed("[ $(systemctl show macro-agent.service --property=User --value) = macro ]")
          agent.succeed("[ $(stat -c %U /home/macro/agent/workspace) = macro ]")
          # The runtime's packages, with muppet and the SDK beside them.
          agent.succeed("[ $(readlink /home/macro/agent/workspace/node_modules) = /home/.macro-agent-runtime/${runtimeVersion}/node_modules ]")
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
          # The daemon's state is masked from the agent, which runs as macro.
          agent.fail(f"nsenter -t {pid} -m -- setpriv --reuid=macro --regid=macro-agent --clear-groups ls /home/.system/teammate-guest")

      with subtest("the teammate unit has no Claude sign-in setup"):
          agent.fail(f"tr '\\0' '\\n' < /proc/{pid}/environ | grep -F HARNESSD_STATE_DIRECTORY")
          agent.fail("test -e /home/macro/agent/.claude.json")
          sign_in = "${nodes.agent.macro.box.harnessd.stateDirectory}/claude"
          agent.succeed(f"install -d -o macro -g macro -m 0700 {sign_in}")
          agent.succeed(f"runuser -u macro -- touch {sign_in}/credential.json")
          as_agent = f"nsenter -t {pid} -m -- setpriv --reuid=macro --regid=macro-agent --clear-groups"
          agent.succeed(f"{as_agent} test -d /home/macro/agent/workspace")
          agent.fail(f"{as_agent} test -r {sign_in}/credential.json")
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
              # Its own browser; its own display only through the gate on
              # :1, never by its VNC or X port.
              agent.succeed(f"{inside} ${pkgs.bash}/bin/bash -c 'exec 3<>/dev/tcp/127.0.0.1/9223'")
              for port in (5901, 6011):
                  agent.fail(f"{inside} ${pkgs.bash}/bin/bash -c 'exec 3<>/dev/tcp/127.0.0.1/{port}'")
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

      # The browser's journal since it last started, the browser network's,
      # the switcher's, and what the stand-in Macro was told.
      current_browser = "journalctl -o cat _SYSTEMD_INVOCATION_ID=$(systemctl show -P InvocationID macro-agent-browser.service)"
      net = "journalctl -o cat -u macro-agent-browser-net.service"
      switcher = "journalctl -o cat -u macro-agent-browser-switch.service"
      told = "journalctl -o cat -u test-macro.service"
      renewals = f"{told} | grep -c '^renew '"
      invocation = "systemctl show macro-agent-browser.service --property=InvocationID --value"
      devtools = "curl --fail --silent http://127.0.0.1:9223/json/version"
      tunnels = "journalctl -o cat -u test-pool.service -u test-pool-other.service | grep -c 'tunnel site.test' || true"

      # The browser is up, browsing directly: silently (no page of its own
      # on the agent's screen; the journal and Macro's events say why), with
      # no proxy, and a site loads without a pool.
      def browsing_directly():
          # The browser started direct (a switch from residential restarts it).
          agent.wait_until_succeeds(f"{current_browser} | grep -E '^browser network: (direct \\(no residential IP\\)|browsing directly)'", timeout=120)
          agent.wait_until_succeeds(devtools, timeout=120)
          agent.fail("curl --fail --silent http://127.0.0.1:9223/json/list | grep -F -e 'file://' -e 'Browsing directly'")
          browser = agent.succeed("systemctl show macro-agent-browser.service --property=MainPID --value").strip()
          agent.succeed(f"tr '\\0' ' ' < /proc/{browser}/cmdline | grep -F -- '--lang=en-US --accept-lang=en-US,en'")
          agent.fail(f"tr '\\0' ' ' < /proc/{browser}/cmdline | grep -F -- --proxy-server")
          before = int(agent.succeed(tunnels).strip())
          page = agent.succeed(f"{browse} http://site.test:8091/")
          assert " en-US" in page and "Europe/Berlin" not in page, page
          agent.succeed(f"[ $({tunnels}) -eq {before} ]")

      # On a residential IP: the site goes through pool <port>.
      def browsing_residential(port):
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: residential (DE)'", timeout=120)
          agent.wait_until_succeeds(devtools, timeout=120)
          count = f"journalctl -o cat -u test-pool.service -u test-pool-other.service | grep -c 'pool {port} tunnel site.test' || true"
          before = int(agent.succeed(count).strip())
          assert "where: Europe/Berlin de" in agent.succeed(f"{browse} http://site.test:8091/")
          agent.succeed(f"[ $({count}) -gt {before} ]")

      with subtest("Macro answering direct starts the browser direct, in en-US, without the pool"):
          # Macro had no residential IP for the agent when agent.env arrived.
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct (no residential IP)'")
          agent.succeed(f"{net} | grep -Fx 'browser network: direct (no residential IP)'")
          browsing_directly()
          agent.succeed(f"{told} | grep -F 'page site.test:8091/'")
          agent.fail("journalctl -u test-pool.service -u test-pool-other.service | grep -F tunnel")
          agent.fail("pgrep -x gost")
          # Renewed, naming no proxy and no fallback.
          agent.wait_until_succeeds(f"{told} | grep -F 'renew None None fallback=None: kept'")

      with subtest("agent.env arriving reads a residential lease: the site goes through the pool, Macro's hosts don't, and the agent can't read the proxy's credentials"):
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 1} /run/test-browser-network.json")
          # A redelivery rewrites agent.env, which restarts the browser
          # network and the browser on it.
          deliver("${goodAgentEnvironment}")
          browsing_residential(3128)
          agent.succeed(f"{net} | grep -F 'browser network: residential (DE), pool reachable'")
          assert "where:" in agent.succeed(f"{browse} http://macro.test:8091/")
          agent.succeed(f"{told} | grep -F 'page macro.test:8091/'")
          agent.fail("journalctl -u test-pool.service | grep -F macro.test")
          agent.fail("journalctl -u test-pool.service | grep -F refused")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 1 fallback=None: kept'")
          # The credentials are the browser network's user's alone: gost
          # runs as it, its files are in its 0700 directory, and what the
          # agent can read (what the browser runs on, root's snapshot, its
          # own runtime directory) has none of them.
          agent.succeed("stat -c '%U %a' /run/macro-browser-net | grep -x 'macro-browser-net 700'")
          agent.succeed("grep -q 'pool-pas[s]' /run/macro-browser-net/setting.json")
          gost = agent.succeed("pgrep -x gost").strip()
          agent.succeed(f"[ $(stat -c %U /proc/{gost}) = macro-browser-net ]")
          agent.fail(f"{sandboxed} cat /run/macro-browser-net/setting.json")
          agent.fail(f"{sandboxed} ls /run/macro-browser-net")
          agent.fail(f"{sandboxed} cat /proc/{gost}/environ")
          # Chromium's port is systemd's, held from boot; gost is on a unix
          # socket only the browser network's user reaches.
          agent.succeed("ss -ltnpH 'sport = :18118' | grep -F 'pid=1,'")
          agent.succeed("test -S /run/macro-browser-net/forwarder.sock")
          agent.fail(f"{sandboxed} grep -rqs 'pool-pas[s]' /run/macro-agent /run/macro-browser-net-public /run/macro-agent-browser-applied.json")
          # Nor can it rewrite what the browser starts on.
          agent.fail(f"{sandboxed} sh -c 'echo {{}} > /run/macro-browser-net-public/browser.json'")
          agent.fail(f"{sandboxed} sh -c 'echo {{}} > /run/macro-agent-browser-applied.json'")
          # The pool's password is in no process's arguments and no log.
          # (The bracket keeps grep's own arguments from matching.)
          agent.fail("grep -l 'pool-pas[s]' /proc/[0-9]*/cmdline")
          agent.fail("journalctl -b | grep 'pool-pas[s]'")
          # Nor can it ask Macro for them: it can't read the computer's
          # browser network key, and the routes refuse its own Macro key.
          agent.fail(f"{sandboxed} cat /var/lib/macrod/browser-network.env")
          agent.fail(f"{sandboxed} ls /run/credentials/macro-agent-browser-net.service")
          own_key = agent.succeed("sed -n 's/^MACRO_API_KEY=\"\\(.*\\)\"$/\\1/p' /var/lib/macrod/agent.env").strip()
          assert own_key == "mak_test", own_key
          refused = int(agent.succeed(f"{told} | grep -c '^refused key' || true").strip())
          agent.succeed(f"[ $({sandboxed} curl --silent --output /dev/null --write-out '%{{http_code}}' --header 'x-macro-user-api-key: {own_key}' http://harness.test:8091/team_agents/me/browser_network) = 403 ]")
          agent.succeed(f"[ $({told} | grep -c '^refused key') -gt {refused} ]")
          # The bytes gost moved reach Macro as telemetry within a minute.
          agent.wait_until_succeeds(f"{told} | grep -E '^usage [0-9a-f-]+ [1-9][0-9]*$'", timeout=120)

      with subtest("a lease Macro moves to another proxy in the same country moves the forwarder, not the browser"):
          before = agent.succeed(invocation).strip()
          agent.succeed("install -m 0644 ${residentialNetwork proxyB 3130 2} /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyB} 2 fallback=None: kept'")
          browsing_residential(3130)
          agent.succeed(f"[ $({invocation}) = {before} ]")

      with subtest("a lease Macro moves to another country restarts the browser on its time zone and locale at once, busy or not"):
          agent.succeed("runuser -u macro -- sh -c 'mkdir -p /run/macro-agent/browser-busy && touch /run/macro-agent/browser-busy/test-job'")
          quiet = f"{switcher} | grep -cFx 'browser network: switching to residential when the browser is quiet' || true"
          waits = int(agent.succeed(quiet).strip())
          before = agent.succeed(invocation).strip()
          agent.succeed("install -m 0644 ${foreignNetwork proxyA 3128 40} /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: residential (FR)'", timeout=60)
          agent.succeed(f"[ $({invocation}) != {before} ]")
          agent.succeed(f"[ $({quiet}) -eq {waits} ]")
          agent.wait_until_succeeds(devtools, timeout=120)
          assert "where: Europe/Paris fr" in agent.succeed(f"{browse} http://site.test:8091/")
          agent.succeed("rm /run/macro-agent/browser-busy/test-job")
          # Back in Germany, as the subtests after expect.
          agent.succeed("install -m 0644 ${residentialNetwork proxyB 3130 41} /run/test-browser-network.json")
          browsing_residential(3130)

      with subtest("a residential lease Macro takes back switches the browser to direct at once"):
          agent.succeed("rm /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{net} | grep -Fx 'browser network: Macro took the residential IP back'")
          agent.wait_until_succeeds(f"{switcher} | grep -Fx 'browser network: switching to direct (no residential IP)'")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct (no residential IP)'")
          browsing_directly()
          # gost and its config, with the proxy's credentials, went with it.
          agent.fail("pgrep -x gost")
          agent.fail("test -e /run/macro-browser-net/forwarder.json")

      with subtest("while direct, a residential IP Macro leases waits for the browser to be quiet, or past its limit, for a moment between steps"):
          agent.succeed("runuser -u macro -- sh -c 'mkdir -p /run/macro-agent/browser-busy && touch /run/macro-agent/browser-busy/test-job'")
          direct = agent.succeed(invocation).strip()
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 3} /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{switcher} | grep -Fx 'browser network: switching to residential when the browser is quiet'")
          # Renewals go on while it waits, and the browser stays as it is.
          waiting = int(agent.succeed(renewals).strip())
          agent.wait_until_succeeds(f"[ $({renewals}) -ge {waiting + 2} ]")
          agent.succeed(f"[ $({invocation}) = {direct} ]")
          agent.succeed(f"{told} | grep -F 'renew ${proxyA} 3 fallback=None: kept'")
          # Past the (shortened) direct limit, a step in flight still holds it.
          agent.succeed(f"[ $({invocation}) = {direct} ]")
          # The step ends and lingers: the browser switches between steps,
          # though the linger is still fresh.
          agent.succeed("runuser -u macro -- sh -c 'touch /run/macro-agent/browser-busy/test-job.linger && rm /run/macro-agent/browser-busy/test-job'")
          agent.wait_until_succeeds(f"{switcher} | grep -E '^browser network: the browser stayed busy for [0-9]+ s; switching between steps$'")
          agent.wait_until_succeeds(f"{switcher} | grep -Fx 'browser network: switching to residential'")
          browsing_residential(3128)
          agent.succeed("rm /run/macro-agent/browser-busy/test-job.linger")

      with subtest("a pool that stops mid-session falls back to direct at once, busy or not; its report is kept until Macro takes it; it is tried again"):
          agent.succeed("runuser -u macro -- sh -c 'touch /run/macro-agent/browser-busy/test-job'")
          before = agent.succeed(invocation).strip()
          agent.succeed("touch /run/test-browser-network-failed-down")
          agent.succeed("systemctl stop test-pool.service")
          agent.wait_until_succeeds(f"{net} | grep -F 'browser network: direct fallback reason=probeFailed failure='")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          browsing_directly()
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 3 fallback=probeFailed'")
          # The report Macro didn't take is sent again until it does.
          agent.wait_until_succeeds(f"{net} | grep -F 'Macro answered 503 to the proxy failing; trying again'")
          agent.fail(f"{told} | grep -F 'failed ${proxyA} 3 probeFailed'")
          agent.succeed("test -f /run/macro-browser-net/failed-${proxyA}-3.json")
          agent.succeed("rm /run/test-browser-network-failed-down")
          agent.wait_until_succeeds(f"{told} | grep -F 'failed ${proxyA} 3 probeFailed'")
          agent.wait_until_fails("test -e /run/macro-browser-net/failed-${proxyA}-3.json")
          # One fallback, one id: on every renewal while it lasts, and on its report.
          agent.wait_until_succeeds(f"[ $({told} | grep -cF 'renew ${proxyA} 3 fallback=probeFailed') -ge 2 ]")
          ids = agent.succeed(f"{told} | grep -F 'renew ${proxyA} 3 fallback=probeFailed' | grep -o ' id=[0-9a-f-]*' | sort -u").split()
          assert len(ids) == 1, ids
          agent.succeed(f"{told} | grep -F 'failed ${proxyA} 3 probeFailed fallback={ids[0][3:]}'")
          agent.succeed(f"{told} | grep -F 'renew ${proxyA} 3 fallback=probeFailed {ids[0]} from=${proxyA} 3: kept'")
          agent.succeed("rm /run/macro-agent/browser-busy/test-job")
          # The pool is back: after the retry interval, at a quiet point.
          agent.succeed("systemctl start test-pool.service")
          agent.wait_until_succeeds(f"{net} | grep -Fx 'browser network: trying the residential IP again'", timeout=90)
          browsing_residential(3128)
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 3 fallback=None: kept'")

      with subtest("a leased proxy whose pool is unreachable keeps the browser direct, and Macro's next lease brings it back"):
          agent.succeed("install -m 0644 ${residentialNetwork proxyC 3129 5} /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{told} | grep -F 'failed ${proxyC} 5 probeFailed'", timeout=90)
          browsing_directly()
          agent.wait_until_succeeds(f"{net} | grep -F 'browser network: reported proxy ${proxyC} failing (probeFailed)'")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyC} 5 fallback=probeFailed'")
          agent.fail("pgrep -x gost")
          # Macro moves the lease to a proxy that works.
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 6} /run/test-browser-network.json")
          browsing_residential(3128)
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 6 fallback=None: kept'")

      with subtest("a forwarder that exits, even cleanly, falls back to direct, is reported, and is tried again"):
          before = agent.succeed(invocation).strip()
          agent.succeed("pkill -TERM -x gost")
          agent.wait_until_succeeds(f"{net} | grep -F 'browser network: direct fallback reason=forwarderExited failure=exited id='")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          browsing_directly()
          agent.wait_until_succeeds(f"{told} | grep -F 'failed ${proxyA} 6 forwarderExited'")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 6 fallback=forwarderExited'")
          agent.wait_until_succeeds(f"{net} | grep -Fx 'browser network: trying the residential IP again'", timeout=90)
          browsing_residential(3128)

      with subtest("a lease Macro moves while its GET fails leaves the old proxy at once, and switches once"):
          requests = f"{switcher} | grep -c '^browser network: switching' || true"
          asked = int(agent.succeed(requests).strip())
          agent.succeed("touch /run/test-browser-network-get-down")
          agent.succeed("install -m 0644 ${residentialNetwork proxyB 3130 7} /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{net} | grep -F 'browser network: Macro moved the lease; leaving the old proxy'")
          agent.wait_until_succeeds(f"{net} | grep -E '^browser network: direct fallback reason=unreachable failure=status id='")
          # No forwarder is left on the old proxy, and the browser is direct.
          agent.fail("pgrep -x gost")
          browsing_directly()
          # The agent can't listen on Chromium's port while gost is down.
          agent.fail(f"{sandboxed} ${pkgs.python3}/bin/python3 -c 'import socket; socket.socket().bind((\"127.0.0.1\", 18118))'")
          agent.succeed("ss -ltnpH 'sport = :18118' | grep -F 'pid=1,'")
          # Renewals naming the old lease keep answering changed; the GET
          # backs off and nothing switches again.
          switched = int(agent.succeed(requests).strip())
          assert switched == asked + 1, (asked, switched)
          waiting = int(agent.succeed(renewals).strip())
          agent.wait_until_succeeds(f"[ $({renewals}) -ge {waiting + 4} ]")
          agent.succeed(f"[ $({requests}) -eq {switched} ]")
          agent.succeed(f"{told} | grep -F 'renew ${proxyA} 6 fallback=unreachable'")
          # Macro answers again, with a setting missing its bypass list: never used.
          agent.succeed("install -m 0644 ${malformedNetwork} /run/test-browser-network.json")
          agent.succeed("rm /run/test-browser-network-get-down")
          agent.wait_until_succeeds(f"{net} | grep -F \"browser network: Macro answered a residential browser network that can't be used; keeping the browser as it is\"", timeout=60)
          agent.fail("pgrep -x gost")
          agent.succeed(f"[ $({requests}) -eq {switched} ]")
          # Then a good one.
          agent.succeed("install -m 0644 ${residentialNetwork proxyB 3130 7} /run/test-browser-network.json")
          browsing_residential(3130)

      with subtest("a residential IP whose provider validity runs out falls back to direct on time"):
          expiries = f"{net} | grep -c '^browser network: direct fallback reason=unreachable failure=expired' || true"
          expired = int(agent.succeed(expiries).strip())
          agent.succeed("${pkgs.jq}/bin/jq --argjson until $(( $(date +%s) + 15 )) '.generation = 8 | .validUntilEpoch = $until' ${residentialNetwork proxyB 3130 7} > /run/test-browser-network.json.new && mv /run/test-browser-network.json.new /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyB} 8 fallback=None: kept'", timeout=60)
          agent.wait_until_succeeds(f"[ $({expiries}) -gt {expired} ]", timeout=60)
          agent.fail("pgrep -x gost")
          browsing_directly()
          # Macro's next lease brings it back.
          agent.succeed("install -m 0644 ${residentialNetwork proxyB 3130 9} /run/test-browser-network.json")
          browsing_residential(3130)

      with subtest("Macro unreachable when the browser network starts starts the browser direct, and its answer brings it back"):
          statuses = f"{net} | grep -c '^browser network: direct fallback reason=unreachable failure=status' || true"
          fell = int(agent.succeed(statuses).strip())
          agent.succeed("touch /run/test-browser-network-down")
          before = agent.succeed(invocation).strip()
          deliver("${goodAgentEnvironment}")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds(f"[ $({statuses}) -gt {fell} ]")
          browsing_directly()
          agent.wait_until_succeeds(f"{net} | grep -F 'Macro answered 503 to the lease renewal'")
          # Macro answers again: told in the first renewal that gets through.
          agent.succeed("rm /run/test-browser-network-down")
          # (The GET may come first and give it the lease it then names.)
          agent.wait_until_succeeds(f"{told} | grep -F ' fallback=unreachable id=' | grep -F 'from=None None: '")
          browsing_residential(3130)

      with subtest("the browser network dying stops gost and leaves the browser direct until it is back"):
          before = agent.succeed(invocation).strip()
          # Macro stays unreachable while it is down, so its restart (5 s
          # later) comes back direct rather than racing the browser's
          # restart back onto the same lease.
          agent.succeed("touch /run/test-browser-network-down")
          # Its process dies, as in a crash: only the main process, so the
          # unit's ExecStopPost (which unpublishes the network) still runs.
          agent.succeed("systemctl kill --kill-whom=main --signal=KILL macro-agent-browser-net.service")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: browsing directly (unreachable)'")
          browsing_directly()
          agent.succeed("rm /run/test-browser-network-down")
          browsing_residential(3130)

      with subtest("a browser network that can't start, and an apply that fails, still leave the browser up"):
          # Its credential past systemd's size limit: LoadCredential fails,
          # so the browser network doesn't start, and the apply is retried.
          retries = "journalctl -u macro-agent-browser-network-restart.service | grep -cF \"couldn't apply the browser network; trying again\" || true"
          tries = int(agent.succeed(retries).strip())
          agent.succeed("cp /var/lib/macrod/browser-network.env /tmp/browser-network.env && head -c 2000000 /dev/zero | tr '\\0' '#' >> /tmp/browser-network.env && echo >> /tmp/browser-network.env")
          agent.succeed("install -m 0600 /tmp/browser-network.env /var/lib/macrod/browser-network.env")
          agent.wait_until_succeeds(f"[ $({retries}) -ge {tries + 2} ]", timeout=60)
          agent.fail("systemctl is-active --quiet macro-agent-browser-net.service")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: browsing directly (unreachable)'", timeout=60)
          browsing_directly()
          deliver("${goodAgentEnvironment}")
          browsing_residential(3130)

      with subtest("the switcher's request is only a signal: root never writes, moves or removes what the agent puts there"):
          agent.succeed("echo keep > /etc/macro-box-switch-target")
          before = agent.succeed(invocation).strip()
          agent.succeed("runuser -u macro -- ln -sfn /etc/macro-box-switch-target /run/macro-agent/browser-network-switch")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds(devtools, timeout=120)
          agent.succeed("[ \"$(cat /etc/macro-box-switch-target)\" = keep ]")
          agent.succeed("test -L /run/macro-agent/browser-network-switch")
          agent.succeed("runuser -u macro -- rm /run/macro-agent/browser-network-switch")
          agent.succeed("rm /etc/macro-box-switch-target")
          browsing_residential(3130)

      with subtest("root's check browses directly on a published file that is missing, linked, someone else's or invalid"):
          check = agent.succeed("systemctl show macro-agent-browser.service --property=ExecStartPre --value | grep -o '/nix/store/[^ ;]*/bin/agent-browser-check' | head -n 1").strip()
          agent.succeed("cp /run/macro-browser-net-public/browser.json /tmp/published.json && chown macro-browser-net /tmp/published.json")
          snapshot = lambda published: agent.succeed(f"{check} /var/lib/macrod/agent.env {published} macro-browser-net /tmp/applied.json 2>&1; cat /tmp/applied.json")
          assert '"mode":"residential"' in snapshot("/tmp/published.json")
          agent.succeed("ln -sfn /tmp/published.json /tmp/linked.json && chown -h macro-browser-net /tmp/linked.json")
          agent.succeed("cp /tmp/published.json /tmp/foreign.json")
          agent.succeed("echo '{\"mode\":\"residential\",\"country\":\"DE\",\"timeZone\":\"Europe/Berlin\",\"locale\":\"de-DE\"}' > /tmp/invalid.json && chown macro-browser-net /tmp/invalid.json")
          for published in ["/tmp/missing.json", "/tmp/linked.json", "/tmp/foreign.json", "/tmp/invalid.json"]:
              said = snapshot(published)
              assert "the agent's browser network isn't published or is invalid; it browses directly" in said, said
              assert '{"mode":"direct","reason":"unreachable","failure":"setting","agent":true}' in said, said

      with subtest("a lease Macro can't renew past the local expiry falls back to direct, still naming the lease"):
          agent.succeed("install -m 0644 ${residentialNetwork proxyA 3128 10} /run/test-browser-network.json")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 10 fallback=None: kept'", timeout=60)
          browsing_residential(3128)
          expiries = f"{net} | grep -c '^browser network: direct fallback reason=unreachable failure=expired' || true"
          expired = int(agent.succeed(expiries).strip())
          # Macro unreachable for the lease, while the pool still works.
          agent.succeed("touch /run/test-browser-network-down")
          agent.wait_until_succeeds(f"[ $({expiries}) -gt {expired} ]", timeout=60)
          browsing_directly()
          agent.fail("pgrep -x gost")
          # Macro answers again: told the lease it fell back from, and back on it.
          agent.succeed("rm /run/test-browser-network-down")
          agent.wait_until_succeeds(f"{told} | grep -F 'renew ${proxyA} 10 fallback=unreachable' | grep -F 'from=${proxyA} 10: kept'")
          browsing_residential(3128)

      with subtest("the wall clock stepping back or forward doesn't expire the lease or restart the browser"):
          before = agent.succeed(invocation).strip()
          expiries = f"{net} | grep -c 'failure=expired' || true"
          expired = int(agent.succeed(expiries).strip())
          for step in ["-30 min", "+60 min", "-30 min"]:
              count = int(agent.succeed(renewals).strip())
              agent.succeed(f"date -s '{step}'")
              agent.wait_until_succeeds(f"[ $({renewals}) -ge {count + 2} ]")
          agent.succeed(f"[ $({invocation}) = {before} ]")
          agent.succeed(f"[ $({expiries}) -eq {expired} ]")
          agent.succeed(devtools)

      with subtest("removing the agent environment stops the agent"):
          agent.succeed("rm /var/lib/macrod/agent.env")
          agent.wait_until_fails("systemctl is-active --quiet macro-agent.service")
          # No agent, no setting: its browser runs direct again.
          agent.wait_until_succeeds("curl --fail --silent http://127.0.0.1:9223/json/version")
          agent.wait_until_succeeds("grep -Fx '{\"agent\":false}' /run/macro-agent-browser-applied.json")
          agent.fail("test -e /run/macro-browser-net-public/browser.json")
          agent.fail("test -e /run/macro-browser-net/setting.json")
          agent.fail("test -e /run/macro-browser-net/forwarder.json")
          agent.fail("pgrep -x gost")
          agent.fail(f"{current_browser} | grep -F 'browser network:'")
          # No journal of the browser network names Macro's hosts or a pool,
          # and none has the pool's password.
          agent.fail("journalctl -b -u 'macro-agent-browser*' | grep -E 'gateway\\.test|harness\\.test|127\\.0\\.0\\.1:31(28|29|30)'")
          agent.fail("journalctl -b | grep 'pool-pas[s]'")
          # No agent, no browser network or switcher.
          agent.fail("systemctl is-active --quiet macro-agent-browser-net.service")
          agent.fail("systemctl is-active --quiet macro-agent-browser-switch.service")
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
