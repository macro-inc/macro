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
  # KEY="value" lines). Macro itself is unreachable but for the gateway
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
    '';
  goodAgentEnvironment = agentEnvironment "http://127.0.0.1:8080/repo.git";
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
    # Macro's gateway (gateway.test), Macro's own host (macro.test) and
    # any other site (site.test), and the residential pools.
    networking.hosts."127.0.0.1" = [
      "gateway.test"
      "macro.test"
      "site.test"
    ];
    systemd.services.test-site = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} site 8091";
    };
    systemd.services.test-pool = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} pool 3128";
    };
    # A second residential proxy, for a lease that moves.
    systemd.services.test-pool-other = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} pool 3130";
    };
    # The switcher's rhythm, seconds instead of minutes; the busy marker's
    # staleness and limit stay as they ship.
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
      serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-fake-macro.py} 41009";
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

      # What `agent.deliver` writes: agent.env. Always rewritten here, as the
      # daemon writes a changed environment.
      def deliver(environment):
          agent.succeed(
              f"cat {environment} > /var/lib/macrod/agent.env.staged"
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

      # The browser network as the guest daemon runs it from the harness's
      # `browser.lease` (`teammates_admin guest`, guest/browser.rs, and
      # `macro-box-guest`, which tests the daemon's own decisions): gost's
      # configuration written root-only, its unit started, its probed socket
      # moved where Chromium's relay connects, and what the browser runs on
      # published. Here the test does those steps, to test the image's half:
      # the unit, the switcher, root's check and the browser on each network.
      current_browser = "journalctl -o cat _SYSTEMD_INVOCATION_ID=$(systemctl show -P InvocationID macro-agent-browser.service)"
      switcher = "journalctl -o cat -u macro-agent-browser-switch.service"
      site = "journalctl -o cat -u test-site.service"
      invocation = "systemctl show macro-agent-browser.service --property=InvocationID --value"
      devtools = "curl --fail --silent http://127.0.0.1:9223/json/version"
      tunnels = "journalctl -o cat -u test-pool.service -u test-pool-other.service | grep -c 'tunnel site.test' || true"
      published = "/run/macro-browser-net-public/browser.json"
      forwarder_configuration = "/run/macro-browser-net-config/forwarder.json"
      fallback_id = "00000000-0000-4000-8000-0000000000f1"

      def publish(part):
          staged = f"{published}.guest-staged"
          agent.succeed(f"echo {shlex.quote(json.dumps(part))} > {staged} && chmod 0644 {staged} && mv -fT {staged} {published}")

      def stop_forwarder():
          agent.succeed(f"systemctl stop macro-browser-net.service && rm -f {forwarder_configuration} /run/macro-browser-net/candidate.sock /run/macro-browser-net/forwarder.sock")

      def lease(port, country="DE", time_zone="Europe/Berlin", locale="de-DE"):
          stop_forwarder()
          gost = {
              "log": {"level": "fatal"},
              "metrics": {"addr": "127.0.0.1:18119", "path": "/metrics"},
              "services": [{
                  "name": "browser",
                  "addr": "/run/macro-browser-net/candidate.sock",
                  "handler": {"type": "http", "chain": "pool"},
                  "listener": {"type": "unix"},
              }],
              "chains": [{"name": "pool", "hops": [{"name": "pool", "nodes": [{
                  "name": "pool",
                  "addr": f"127.0.0.1:{port}",
                  "connector": {"type": "http", "auth": {"username": "pool-user", "password": "pool-pass"}},
                  "dialer": {"type": "tcp"},
              }]}]}],
          }
          agent.succeed(f"install -m 0600 /dev/null {forwarder_configuration} && echo {shlex.quote(json.dumps(gost))} > {forwarder_configuration}")
          agent.succeed("systemctl start macro-browser-net.service")
          agent.wait_until_succeeds("test -S /run/macro-browser-net/candidate.sock")
          agent.succeed("mv -fT /run/macro-browser-net/candidate.sock /run/macro-browser-net/forwarder.sock")
          publish({"mode": "residential", "country": country, "timeZone": time_zone, "locale": locale, "bypass": ["macro.test"]})

      def direct(reason="noResidentialIp", failure=None, fallback=None):
          stop_forwarder()
          publish({"mode": "direct", "reason": reason, "failure": failure, "fallback": fallback})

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

      with subtest("with no residential IP the browser runs direct, in en-US, without the pool"):
          direct()
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct (no residential IP)'")
          browsing_directly()
          agent.succeed(f"{site} | grep -F 'page site.test:8091/'")
          agent.fail("journalctl -u test-pool.service -u test-pool-other.service | grep -F tunnel")
          agent.fail("pgrep -x gost")

      with subtest("a residential lease: the site goes through the pool, Macro's hosts don't, and the agent can't read the proxy's credentials"):
          lease(3128)
          browsing_residential(3128)
          assert "where:" in agent.succeed(f"{browse} http://macro.test:8091/")
          agent.succeed(f"{site} | grep -F 'page macro.test:8091/'")
          agent.fail("journalctl -u test-pool.service | grep -F macro.test")
          agent.fail("journalctl -u test-pool.service | grep -F refused")
          # The credentials are root's and gost's alone: gost runs as its own
          # user and reads them as a credential of its unit; its sockets are
          # in that user's 0700 directory; what the agent can read (what the
          # browser runs on, root's snapshot, its own runtime directory) has
          # none of them.
          agent.succeed("stat -c '%U %a' /run/macro-browser-net | grep -x 'macro-browser-net 700'")
          agent.succeed("stat -c '%U %a' /run/macro-browser-net-config | grep -x 'root 700'")
          agent.succeed("stat -c '%U %a' /run/macro-browser-net-public | grep -x 'root 755'")
          gost = agent.succeed("pgrep -x gost").strip()
          agent.succeed(f"[ $(stat -c %U /proc/{gost}) = macro-browser-net ]")
          agent.fail(f"{sandboxed} cat {forwarder_configuration}")
          agent.fail(f"{sandboxed} ls /run/macro-browser-net")
          agent.fail(f"{sandboxed} ls /run/credentials/macro-browser-net.service")
          agent.fail(f"{sandboxed} cat /proc/{gost}/environ")
          # Chromium's port is systemd's, held from boot; gost is on a unix
          # socket only its user reaches.
          agent.succeed("ss -ltnpH 'sport = :18118' | grep -F 'pid=1,'")
          agent.succeed("test -S /run/macro-browser-net/forwarder.sock")
          agent.fail(f"{sandboxed} grep -rqs 'pool-pas[s]' /run/macro-agent /run/macro-browser-net-public /run/macro-agent-browser-applied.json")
          # Nor can it rewrite what the browser starts on.
          agent.fail(f"{sandboxed} sh -c 'echo {{}} > {published}'")
          agent.fail(f"{sandboxed} sh -c 'echo {{}} > /run/macro-agent-browser-applied.json'")
          # The pool's password is in no process's arguments and no log.
          # (The bracket keeps grep's own arguments from matching.)
          agent.fail("grep -l 'pool-pas[s]' /proc/[0-9]*/cmdline")
          agent.fail("journalctl -b | grep 'pool-pas[s]'")
          # gost is bound to the guest daemon: it never runs without it.
          agent.succeed("systemctl show -P BindsTo macro-browser-net.service | grep -Fw teammate-guest.service")

      with subtest("a lease moved to another proxy in the same country moves the forwarder, not the browser"):
          before = agent.succeed(invocation).strip()
          lease(3130)
          browsing_residential(3130)
          agent.succeed(f"[ $({invocation}) = {before} ]")

      with subtest("a lease in another country restarts the browser on its time zone and locale at once, busy or not"):
          agent.succeed("runuser -u macro -- sh -c 'mkdir -p /run/macro-agent/browser-busy && touch /run/macro-agent/browser-busy/test-job'")
          quiet = f"{switcher} | grep -cFx 'browser network: switching to residential when the browser is quiet' || true"
          waits = int(agent.succeed(quiet).strip())
          before = agent.succeed(invocation).strip()
          lease(3128, country="FR", time_zone="Europe/Paris", locale="fr-FR")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: residential (FR)'", timeout=60)
          agent.succeed(f"[ $({invocation}) != {before} ]")
          agent.succeed(f"[ $({quiet}) -eq {waits} ]")
          agent.wait_until_succeeds(devtools, timeout=120)
          assert "where: Europe/Paris fr" in agent.succeed(f"{browse} http://site.test:8091/")
          agent.succeed("rm /run/macro-agent/browser-busy/test-job")
          # Back in Germany, as the subtests after expect.
          lease(3130)
          browsing_residential(3130)

      with subtest("no residential IP any more switches the browser to direct at once"):
          direct()
          agent.wait_until_succeeds(f"{switcher} | grep -Fx 'browser network: switching to direct (no residential IP)'")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: direct (no residential IP)'")
          browsing_directly()
          agent.fail("pgrep -x gost")

      with subtest("while direct, a residential IP waits for the browser to be quiet, or past its limit, for a moment between steps"):
          agent.succeed("runuser -u macro -- sh -c 'mkdir -p /run/macro-agent/browser-busy && touch /run/macro-agent/browser-busy/test-job'")
          before = agent.succeed(invocation).strip()
          lease(3128)
          agent.wait_until_succeeds(f"{switcher} | grep -Fx 'browser network: switching to residential when the browser is quiet'")
          # Past the (shortened) direct limit, a step in flight still holds it.
          agent.succeed("sleep 7")
          agent.succeed(f"[ $({invocation}) = {before} ]")
          # The step ends and lingers: the browser switches between steps,
          # though the linger is still fresh.
          agent.succeed("runuser -u macro -- sh -c 'touch /run/macro-agent/browser-busy/test-job.linger && rm /run/macro-agent/browser-busy/test-job'")
          agent.wait_until_succeeds(f"{switcher} | grep -E '^browser network: the browser stayed busy for [0-9]+ s; switching between steps$'")
          agent.wait_until_succeeds(f"{switcher} | grep -Fx 'browser network: switching to residential'")
          browsing_residential(3128)
          agent.succeed("rm /run/macro-agent/browser-busy/test-job.linger")

      with subtest("a fallback from a residential IP switches the browser to direct at once, busy or not"):
          agent.succeed("runuser -u macro -- sh -c 'touch /run/macro-agent/browser-busy/test-job'")
          before = agent.succeed(invocation).strip()
          direct("probeFailed", "tunnel_refused", {"id": fallback_id, "proxyId": "00000000-0000-4000-8000-00000000000a", "generation": 3})
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: browsing directly (probeFailed)'")
          browsing_directly()
          # Root's snapshot keeps the fallback, which a restarted daemon reads back.
          applied = json.loads(agent.succeed("cat /run/macro-agent-browser-applied.json"))
          assert applied["fallback"]["id"] == fallback_id, applied
          agent.succeed("rm /run/macro-agent/browser-busy/test-job")
          lease(3130)
          browsing_residential(3130)

      with subtest("nothing published (the daemon restarting) browses directly, Macro unreachable"):
          before = agent.succeed(invocation).strip()
          stop_forwarder()
          agent.succeed(f"rm {published}")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
          agent.wait_until_succeeds(f"{current_browser} | grep -Fx 'browser network: browsing directly (unreachable)'")
          browsing_directly()
          lease(3130)
          browsing_residential(3130)

      with subtest("a switch before the agent's desktop starts leaves the browser to it, which opens maximized under Openbox"):
          # A restored computer starts the agent's desktop once the agent has
          # (macro-agent-desktop), and the daemon publishes the lease before:
          # the switcher's request comes while the browser hasn't started.
          agent.succeed("systemctl stop macro-agent-display.service")
          agent.fail("systemctl is-active --quiet macro-agent-browser.service")
          restart = "systemctl show macro-agent-browser-restart.service --property=InvocationID --value"
          before = agent.succeed(restart).strip()
          agent.succeed("runuser -u macro -- sh -c 'date +%s%N > /run/macro-agent/browser-network-switch'")
          agent.wait_until_succeeds(f"[ \"$({restart})\" != '{before}' ] && systemctl show macro-agent-browser-restart.service --property=ActiveState --value | grep -Fx inactive")
          agent.succeed("systemctl show macro-agent-browser-restart.service --property=Result --value | grep -Fx success")
          # Not started ahead of its desktop: Chromium without Openbox comes
          # up half the display wide, and Openbox adopts it at that size.
          for unit in ["macro-agent-browser", "macro-agent-openbox", "macro-agent-display"]:
              agent.fail(f"systemctl is-active --quiet {unit}.service")
          agent.succeed("systemctl start macro-agent-desktop.target")
          agent.wait_for_unit("macro-agent-browser.service")
          display_pid = agent.succeed("systemctl show macro-agent-display.service --property=MainPID --value").strip()
          on_desktop = f"nsenter -t {display_pid} -m -- {sandboxed}"
          xdotool = "${pkgs.lib.getExe pkgs.xdotool}"
          xprop = "${pkgs.lib.getExe pkgs.xprop}"
          window = agent.wait_until_succeeds(f"{on_desktop} {xdotool} search --onlyvisible --class chromium", timeout=120).split()[0]
          agent.wait_until_succeeds(
              f"{on_desktop} {xprop} -id {window} _NET_WM_STATE | grep -q _NET_WM_STATE_MAXIMIZED_HORZ"
          )
          geometry = agent.succeed(f"{on_desktop} {xdotool} getwindowgeometry --shell {window}").splitlines()
          assert "X=0" in geometry and "Y=0" in geometry and "WIDTH=1920" in geometry, geometry
          # It started on what is published.
          browsing_residential(3130)
          # A request while the browser runs restarts it.
          before = agent.succeed(invocation).strip()
          agent.succeed("runuser -u macro -- sh -c 'date +%s%N > /run/macro-agent/browser-network-switch'")
          agent.wait_until_succeeds(f"[ $({invocation}) != {before} ]")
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
          agent.succeed(f"cp {published} /tmp/published.json")
          snapshot = lambda candidate: agent.succeed(f"{check} /var/lib/macrod/agent.env {candidate} root /tmp/applied.json 2>&1; cat /tmp/applied.json")
          assert '"mode":"residential"' in snapshot("/tmp/published.json")
          agent.succeed("ln -sfn /tmp/published.json /tmp/linked.json")
          agent.succeed("cp /tmp/published.json /tmp/foreign.json && chown macro /tmp/foreign.json")
          agent.succeed("echo '{\"mode\":\"residential\",\"country\":\"DE\",\"timeZone\":\"Europe/Berlin\",\"locale\":\"de-DE\"}' > /tmp/invalid.json")
          for candidate in ["/tmp/missing.json", "/tmp/linked.json", "/tmp/foreign.json", "/tmp/invalid.json"]:
              said = snapshot(candidate)
              assert "the agent's browser network isn't published or is invalid; it browses directly" in said, said
              assert '{"mode":"direct","reason":"unreachable","failure":"setting","agent":true}' in said, said

      with subtest("removing the agent stops the agent"):
          # `agent.remove`: the daemon stops gost and unpublishes, then
          # removes agent.env.
          stop_forwarder()
          agent.succeed(f"rm {published}")
          agent.succeed("rm /var/lib/macrod/agent.env")
          agent.wait_until_fails("systemctl is-active --quiet macro-agent.service")
          # No agent: its browser runs plain again.
          agent.wait_until_succeeds("curl --fail --silent http://127.0.0.1:9223/json/version")
          agent.wait_until_succeeds("grep -Fx '{\"agent\":false}' /run/macro-agent-browser-applied.json")
          agent.fail("pgrep -x gost")
          agent.fail(f"{current_browser} | grep -F 'browser network:'")
          # No journal names a pool, and none has the pool's password.
          agent.fail("journalctl -b -u 'macro-agent-browser*' -u macro-browser-net.service | grep -E '127\\.0\\.0\\.1:31(28|29|30)'")
          agent.fail("journalctl -b | grep 'pool-pas[s]'")
          # No agent, no switcher.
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

      with subtest("a person's computer has no agent inbox, environment or runtime bucket"):
          enrolled.fail("test -e /run/macro-agent-inbox")
          enrolled.fail("test -e /var/lib/macrod/agent.env")
          enrolled.fail("test -e /var/lib/macrod/runtime-bucket-url")
          enrolled.fail("systemctl cat macro-agent-apply.service macro-agent-apply.path")
          print(enrolled.succeed("journalctl -b -o short-monotonic -u fake-macro"))
    '';
}
