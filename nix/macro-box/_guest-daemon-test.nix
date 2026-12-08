# The teammate guest daemon (`teammates_admin guest serve`) on an agent
# teammate's computer, against a fake harness on loopback that speaks the
# claim and the socket as the contract says: it claims a credential for the
# enrollment's generation and stores it root-only, says hello on the
# socket, pings, dials again when another socket replaces it (4409), and
# the agent's sandbox can't see its state. The claim records the
# enrollment's runtime bucket. On the second socket it asks for the
# runtime's status (none: the image carries no runtime), installs the first
# runtime, which starts the waiting agent, then runs runtime transactions
# through the daemon's Rust transaction against a fake agent (muppet's
# maintenance bridge: ready and drain receipts) and a bundle the fake
# harness serves as the computer's runtime bucket: one applied (which keeps
# the runtime it retired while the agent's child works in it, and a later
# transaction prunes once it exits), one refused (digest), one rolled back,
# another install refused (the agent runs), and
# one interrupted by killing the daemon, which its next start rolls back. On the third socket the test
# asks for the agent's commands one at a time: a deliver installs the
# environment file and restarts the agent, a malformed one is refused.
# Then the browser network: a lease starts gost (macro-browser-net.service,
# as its own user) on a stand-in residential pool, probed through it to the
# gateway, and publishes the browser's network; a lease whose pool is down
# falls back to direct and says so in an event; a lease the harness stops
# renewing falls back when it runs out; `none` stops gost and publishes
# direct. A remove deletes the environment, unpublishes the network and
# leaves the agent stopped. Then the screen, clipboard and home
# commands: a take-over shuts the display gate and writes the agent's drive
# files, its hand-back opens the gate, an identify writes the agent's
# state/harness-id (the captcha's take-over link), a clipboard check reads
# the agent's secret marks, and a home rebuild with nothing to switch to
# says so. Last, a Home Manager status the agent plants as a FIFO or a
# symlink: the daemon still says hello at once, and never follows the
# symlink. Every hello reports the image's revision (`/etc/macro/revision`),
# which the image, not the daemon's package, carries.
{
  pkgs,
  guest,
  macrod,
  harnessd,
  teammateGuest,
}:
let
  harnessPort = 8090;
  computerId = "0193f0c4-5b6a-7c00-8d2e-3f4a5b6c7d8e";
  secret = "5f1c0e6a9b2d4c8e7f3a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b2c1d0e";
  credential = "mgc_0123456789ab_abcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcd";
  events = "/var/lib/fake-harness/events.jsonl";
  # The daemon's version, which its hello reports.
  version = (pkgs.lib.importTOML ../../tooling/teammates_admin/Cargo.toml).package.version;
  bucket = "http://127.0.0.1:${toString harnessPort}/bucket";
  # Each command's id, and the bundle version it asks for.
  ids = {
    status = "0193f0c4-5b6a-7c00-8d2e-00000000a001";
    applied = "0193f0c4-5b6a-7c00-8d2e-00000000a002";
    digest = "0193f0c4-5b6a-7c00-8d2e-00000000a003";
    rollback = "0193f0c4-5b6a-7c00-8d2e-00000000a004";
    install = "0193f0c4-5b6a-7c00-8d2e-00000000a005";
    interrupted = "0193f0c4-5b6a-7c00-8d2e-00000000a006";
    deliver = "0193f0c4-5b6a-7c00-8d2e-00000000a007";
    refused = "0193f0c4-5b6a-7c00-8d2e-00000000a008";
    remove = "0193f0c4-5b6a-7c00-8d2e-00000000a009";
    reinstall = "0193f0c4-5b6a-7c00-8d2e-00000000a00a";
    take = "0193f0c4-5b6a-7c00-8d2e-00000000a00b";
    release = "0193f0c4-5b6a-7c00-8d2e-00000000a00c";
    held = "0193f0c4-5b6a-7c00-8d2e-00000000a00d";
    clear = "0193f0c4-5b6a-7c00-8d2e-00000000a00e";
    rebuild = "0193f0c4-5b6a-7c00-8d2e-00000000a00f";
    rebuildFailed = "0193f0c4-5b6a-7c00-8d2e-00000000a010";
    identify = "0193f0c4-5b6a-7c00-8d2e-00000000a011";
    lease = "0193f0c4-5b6a-7c00-8d2e-00000000a012";
    leaseDown = "0193f0c4-5b6a-7c00-8d2e-00000000a013";
    leaseShort = "0193f0c4-5b6a-7c00-8d2e-00000000a014";
    leaseAgain = "0193f0c4-5b6a-7c00-8d2e-00000000a015";
    none = "0193f0c4-5b6a-7c00-8d2e-00000000a016";
    leaseLast = "0193f0c4-5b6a-7c00-8d2e-00000000a017";
  };
  # The stand-in residential pools (files/test-browser-network.py): one up,
  # and a port where none listens. The gateway and any site answer on
  # `sitePort`.
  poolPort = 3128;
  downPoolPort = 3129;
  sitePort = 8091;
  proxyId = "00000000-0000-4000-8000-00000000000a";
  # The computer's harness, which `screen.identify` names.
  harnessId = "0193f0c4-5b6a-7c00-8d2e-0000000000aa";
  drive = "0123456789abcdef01234567";
  # 2025-12-05T00:00:00Z.
  takenAtMs = 1764892800000;
  versions = {
    applied = "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
    digest = "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2";
    rollback = "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3";
    install = "d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4";
    interrupted = "e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5";
  };
  enrollment = pkgs.writeText "enrollment.json" (
    builtins.toJSON {
      computer_id = computerId;
      generation = 7;
      pairing_id = "0193f0c4-5b6a-7c00-8d2e-000000000001";
      device_secret = "mhds_device";
      name = "test computer";
      deployment = {
        environment = "local";
        agent_harness_url = "http://127.0.0.1:${toString harnessPort}";
        document_storage_url = "http://127.0.0.1:${toString harnessPort}";
        app_url = "http://127.0.0.1:${toString harnessPort}";
        egress_url = "http://127.0.0.1:${toString harnessPort}";
        runtime_bucket_url = bucket;
      };
      role = "agent";
      guest_secret = secret;
    }
  );
  # The harness's side of the contract: the claim answers one credential,
  # and the socket accepts it as a bearer. The first connection is replaced
  # (4409) once it has pinged; later ones stay. The second sends the
  # commands one at a time, each once the one before has its outcome. Every
  # outcome is acked. Every request is a line in `events`. It serves the
  # fixture bundle as every version's, from the computer's bucket. The test
  # sends an agent command on the latest socket with
  # `POST /test/agent/<name>`.
  fakeHarness =
    pkgs.writers.writePython3 "fake-harness"
      {
        libraries = [ pkgs.python3Packages.aiohttp ];
        # The credential is longer than a line.
        flakeIgnore = [ "E501" ];
      }
      ''
        import hashlib
        import json

        from aiohttp import WSMsgType, web

        CREDENTIAL = "${credential}"
        BUNDLE = "/etc/fixture-bundle"
        with open(BUNDLE, "rb") as archive:
            DIGEST = hashlib.sha256(archive.read()).hexdigest()


        def lease(generation, port, valid_for_ms=600000):
            return {
                "area": "browser",
                "command": "lease",
                "setting": {
                    "proxyId": "${proxyId}",
                    "generation": generation,
                    "country": "DE",
                    "timeZone": "Europe/Berlin",
                    "locale": "de-DE",
                    "bypass": ["macro.test"],
                    "upstream": {
                        "scheme": "http",
                        "host": "127.0.0.1",
                        "port": port,
                        "username": "pool-user",
                        "password": "pool-pass",
                    },
                    "probe": "http://gateway.test:${toString sitePort}",
                    "validForMs": valid_for_ms,
                },
            }


        def bundle(version, digest=DIGEST):
            return {
                "version": version,
                "digest": digest,
                "url": f"${bucket}/agent-runtime-bundles/{version}/runtime.tar.zst?X-Amz-Signature=fixture",
            }


        COMMANDS = [
            ("${ids.status}", {"area": "runtime", "command": "status"}),
            ("${ids.install}", {"area": "runtime", "command": "install", "bundle": bundle("${versions.install}")}),
            ("${ids.applied}", {"area": "runtime", "command": "update", "bundle": bundle("${versions.applied}")}),
            ("${ids.digest}", {"area": "runtime", "command": "update", "bundle": bundle("${versions.digest}", "0" * 64)}),
            ("${ids.rollback}", {"area": "runtime", "command": "update", "bundle": bundle("${versions.rollback}")}),
            ("${ids.reinstall}", {"area": "runtime", "command": "install", "bundle": bundle("${versions.rollback}")}),
            ("${ids.interrupted}", {"area": "runtime", "command": "update", "bundle": bundle("${versions.interrupted}")}),
        ]
        AGENT_COMMANDS = {
            "deliver": ("${ids.deliver}", {
                "area": "agent",
                "command": "deliver",
                "environment": {"MACRO_AGENT_NAME": "Ada", "MACRO_API_KEY": "mak_fixture"},
            }),
            "refused": ("${ids.refused}", {
                "area": "agent",
                "command": "deliver",
                "environment": {"MACRO_API_KEY": "mak_other", "lower_case": "x"},
            }),
            "lease": ("${ids.lease}", lease(3, ${toString poolPort})),
            "leaseDown": ("${ids.leaseDown}", lease(4, ${toString downPoolPort})),
            "leaseShort": ("${ids.leaseShort}", lease(5, ${toString poolPort}, 8000)),
            "leaseAgain": ("${ids.leaseAgain}", lease(6, ${toString poolPort})),
            "leaseLast": ("${ids.leaseLast}", lease(7, ${toString poolPort})),
            "none": ("${ids.none}", {"area": "browser", "command": "none"}),
            "remove": ("${ids.remove}", {"area": "agent", "command": "remove"}),
            "take": ("${ids.take}", {
                "area": "screen",
                "command": "take",
                "drive": {"id": "${drive}", "driver": "Driver Name", "takenAtMs": ${toString takenAtMs}},
            }),
            "release": ("${ids.release}", {
                "area": "screen",
                "command": "release",
                "drive": {"id": "${drive}", "driver": "Driver Name", "takenAtMs": ${toString takenAtMs}},
                "handBack": {"returnedAtMs": ${toString (takenAtMs + 61000)}, "note": "all yours"},
            }),
            "identify": ("${ids.identify}", {"area": "screen", "command": "identify", "harnessId": "${harnessId}"}),
            "held": ("${ids.held}", {"area": "clipboard", "command": "check"}),
            "clear": ("${ids.clear}", {"area": "clipboard", "command": "check"}),
            "rebuild": ("${ids.rebuild}", {"area": "home", "command": "rebuild"}),
            "rebuildFailed": ("${ids.rebuildFailed}", {"area": "home", "command": "rebuild"}),
        }
        connections = 0
        latest = None


        def record(event):
            with open("${events}", "a") as log:
                log.write(json.dumps(event) + "\n")


        async def send_envelope(ws, id, command):
            await ws.send_json({
                "frame": "command",
                "envelope": {
                    "id": id,
                    "traceparent": None,
                    "deadlineMs": 600000,
                    "command": command,
                },
            })


        async def agent_command(request):
            id, command = AGENT_COMMANDS[request.match_info["name"]]
            await send_envelope(latest, id, command)
            return web.Response(text="sent")


        async def send_command(ws, index):
            if index >= len(COMMANDS):
                return
            id, command = COMMANDS[index]
            await send_envelope(ws, id, command)


        async def claim(request):
            record({
                "kind": "claim",
                "computer": request.match_info["computer"],
                "body": await request.json(),
            })
            return web.json_response({"credential": CREDENTIAL})


        async def download(request):
            record({"kind": "download", "version": request.match_info["version"]})
            return web.FileResponse(BUNDLE)


        async def socket(request):
            global connections, latest
            if request.headers.get("Authorization") != f"Bearer {CREDENTIAL}":
                return web.Response(status=401)
            connections += 1
            connection = connections
            ws = web.WebSocketResponse(autoping=False)
            await ws.prepare(request)
            latest = ws
            async for message in ws:
                if message.type == WSMsgType.TEXT:
                    frame = json.loads(message.data)
                    record({
                        "kind": "frame",
                        "connection": connection,
                        "frame": frame,
                    })
                    if frame["frame"] == "hello" and connection == 2:
                        await send_command(ws, 0)
                    elif frame["frame"] == "outcome":
                        await ws.send_json({"frame": "ack", "id": frame["id"]})
                        sent = [id for id, _ in COMMANDS]
                        if connection == 2 and frame["id"] in sent:
                            await send_command(ws, sent.index(frame["id"]) + 1)
                elif message.type == WSMsgType.PING:
                    await ws.pong(message.data)
                    record({"kind": "ping", "connection": connection})
                    if connection == 1:
                        await ws.close(code=4409, message=b"replaced")
                        break
            return ws


        app = web.Application()
        app.add_routes([
            web.post("/computers/{computer}/guest/claim", claim),
            web.get("/computers/guest/ws", socket),
            web.get("/bucket/agent-runtime-bundles/{version}/runtime.tar.zst", download),
            web.post("/test/agent/{name}", agent_command),
        ])
        web.run_app(app, host="127.0.0.1", port=${toString harnessPort})
      '';
  # The agent, as muppet's maintenance bridge behaves
  # (`packages/muppet/host/maintenance.ts`): once its brain is checked out,
  # each start writes a readiness receipt for the runtime selected then
  # (unless `state/unready` lists it), and while fenced it drains.
  fakeAgent =
    pkgs.writers.writePython3 "fake-agent"
      {
        flakeIgnore = [ "E501" ];
      }
      ''
        import json
        import os
        import subprocess
        import sys
        import time

        CONTROL = "/run/macro-agent-runtime"
        BUNDLES = "/home/.macro-agent-runtime"
        STATE = "/home/macro/agent/state"
        INVOCATION = os.environ["INVOCATION_ID"]


        def identity():
            try:
                version = os.readlink(f"{BUNDLES}/current")
            except OSError:
                return "none"
            with open(f"{BUNDLES}/{version}/identity") as file:
                return file.read().strip()


        def write(name, value):
            temporary = f"{CONTROL}/receipts/{name}.{INVOCATION}.new"
            with open(temporary, "w") as file:
                json.dump(value, file)
            os.rename(temporary, f"{CONTROL}/receipts/{name}")


        runtime = identity()
        # On the first runtime it leaves a child working in that runtime's
        # bundle, as a call would: the unit's KillMode=process keeps it
        # through the update's restart.
        if runtime.startswith("${versions.install}:"):
            subprocess.Popen(
                [sys.executable, "-c", "import time\nwhile True:\n    time.sleep(60)", "hold-retired-runtime"],
                cwd=f"{BUNDLES}/${versions.install}",
            )
        while not os.path.exists(f"{STATE}/boot-head"):
            time.sleep(0.2)
        with open(f"{STATE}/boot-head") as file:
            head = file.read().strip()
        unready = set()
        if os.path.exists(f"{STATE}/unready"):
            with open(f"{STATE}/unready") as file:
                unready = set(file.read().split())
        if runtime not in unready:
            write("ready", {"invocation": INVOCATION, "runtime": runtime, "head": head})
        while True:
            try:
                with open(f"{CONTROL}/fence") as file:
                    token = file.read().strip()
                write("drained", {"invocation": INVOCATION, "token": token})
            except OSError:
                pass
            time.sleep(0.2)
      '';
in
pkgs.testers.runNixOSTest {
  name = "macro-box-guest";
  # The guest sets nixpkgs.config (its unfree allowances).
  node.pkgsReadOnly = false;
  nodes.agent =
    { lib, ... }:
    {
      imports = [ guest ];
      macro.box = {
        inherit macrod;
        harnessd.package = harnessd;
        agentMode = true;
        dataDisk = null;
        claudeCode = pkgs.writeShellScriptBin "claude" "env";
        claudeCodeFirstRunSeed = false;
        agent.guest.package = teammateGuest;
      };
      virtualisation.memorySize = 4096;
      virtualisation.cores = 4;

      # A runtime bundle of this tree's runtime's template (the starter's
      # package.json) and muppet, which the brain below is compatible with.
      environment.etc."fixture-template.json".source = ../../packages/starter-agent/package.json;
      environment.etc."fixture-bundle".source =
        pkgs.runCommand "fixture-runtime-bundle" { nativeBuildInputs = [ pkgs.zstd ]; }
          ''
            mkdir -p work/node_modules/@macro-inc/muppet
            cp ${../../packages/starter-agent/package.json} work/template.json
            cp ${../../packages/muppet/package.json} work/node_modules/@macro-inc/muppet/package.json
            tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -C work \
              -cf - template.json node_modules | zstd -q -c >$out
          '';

      # The agent's service runs the fake agent, in the agent's sandbox. It
      # keeps its conditions on agent.env, which the test writes before the
      # daemon delivers one, and on a selected runtime.
      systemd.services.macro-agent = {
        serviceConfig = {
          ExecStart = lib.mkForce fakeAgent;
          ExecStopPost = lib.mkForce [ ];
          LoadCredential = lib.mkForce [ ];
        };
      };

      systemd.services.fake-harness = {
        wantedBy = [ "multi-user.target" ];
        before = [ "teammate-guest.service" ];
        serviceConfig = {
          ExecStart = fakeHarness;
          StateDirectory = "fake-harness";
        };
      };
      # Macro's gateway and a site, and a residential pool.
      networking.hosts."127.0.0.1" = [
        "gateway.test"
        "site.test"
      ];
      systemd.services.test-site = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} site ${toString sitePort}";
      };
      systemd.services.test-pool = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${./files/test-browser-network.py} pool ${toString poolPort}";
      };
    };

  testScript =
    { nodes, ... }:
    let
      # The flake's rev, or its `-dirty` rev, as the image's /etc names it.
      revision = nodes.agent.macro.box.revision;
    in
    assert revision != null;
    ''
    import json

    state = "/home/.system/teammate-guest"
    bundles = "/home/.macro-agent-runtime"
    workspace = "/home/macro/agent/workspace"
    as_agent = "runuser -u macro -- env HOME=/home/macro/agent"

    def seen():
        return [json.loads(line) for line in agent.succeed("cat ${events} || true").splitlines()]

    def wait_for(description, predicate, timeout=900):
        def check(_):
            return any(predicate(event) for event in seen())
        agent.log(f"waiting for {description}")
        retry(check, timeout_seconds=timeout)

    def frames():
        return [event["frame"] for event in seen() if event["kind"] == "frame"]

    def outcome(id):
        wait_for(f"the outcome of {id}", lambda event: event["kind"] == "frame" and event["frame"]["frame"] == "outcome" and event["frame"]["id"] == id)
        return next(frame["outcome"] for frame in frames() if frame["frame"] == "outcome" and frame["id"] == id)

    def progress(id):
        return [frame["progress"] for frame in frames() if frame["frame"] == "progress" and frame["id"] == id]

    def selection():
        return agent.succeed(f"readlink {bundles}/current || echo none").strip()

    def ready_runtime():
        return json.loads(agent.succeed("cat /run/macro-agent-runtime/receipts/ready"))["runtime"]

    agent.wait_for_unit("multi-user.target")
    agent.wait_for_open_port(${toString harnessPort})

    with subtest("without an enrollment the daemon waits"):
        agent.wait_for_unit("teammate-guest.service")
        agent.fail(f"test -e {state}/credential")
        assert seen() == [], seen()

    with subtest("with its brain checked out, the agent waits for a runtime"):
        digest = agent.succeed("sha256sum /etc/fixture-bundle | cut -d' ' -f1").strip()
        agent.succeed(
            f"install -d -o macro -g macro {workspace}",
            f"cp /etc/fixture-template.json {workspace}/package.json",
            f"chown macro:macro {workspace}/package.json",
            f"{as_agent} git -C {workspace} init -q -b main",
            f"{as_agent} git -C {workspace} add package.json",
            f"{as_agent} git -C {workspace} -c user.name=Fixture -c user.email=fixture@example.com commit -qm brain",
        )
        head = agent.succeed(f"{as_agent} git -C {workspace} rev-parse HEAD").strip()
        agent.succeed(
            "install -d -m 0755 /var/lib/macrod",
            "install -m 0600 -o macro -g macro /dev/null /var/lib/macrod/agent.env",
            "echo 'MACRO_AGENT_NAME=\"Staged\"' > /var/lib/macrod/agent.env",
            f"echo {head} > /home/macro/agent/state/last-good",
            f"echo ${versions.rollback}:{digest} ${versions.interrupted}:{digest} > /home/macro/agent/state/unready",
            f"echo {head} > /home/macro/agent/state/boot-head",
            "chown macro:macro /home/macro/agent/state/*",
            "systemctl restart macro-agent",
        )
        # The image carries no runtime: its unit's condition keeps it down.
        agent.succeed("[ $(systemctl show macro-agent.service --property=ConditionResult --value) = no ]")
        agent.fail("systemctl is-active --quiet macro-agent.service")
        assert selection() == "none", selection()

    with subtest("it claims a credential for the enrollment's generation"):
        agent.succeed("install -d -m 0755 /run/macro")
        agent.succeed("install -m 0600 ${enrollment} /run/macro/enrollment.json")
        wait_for("the claim", lambda event: event["kind"] == "claim")
        claim = next(event for event in seen() if event["kind"] == "claim")
        assert claim["computer"] == "${computerId}", claim
        assert claim["body"] == {"generation": 7, "secret": "${secret}"}, claim

    with subtest("the claim records the enrollment's runtime bucket"):
        agent.wait_until_succeeds("test -s /var/lib/macrod/runtime-bucket-url")
        assert agent.succeed("cat /var/lib/macrod/runtime-bucket-url") == "${bucket}\n"
        assert agent.succeed("stat -c '%a %U' /var/lib/macrod/runtime-bucket-url").strip() == "644 root"

    with subtest("the credential is root's alone"):
        agent.wait_until_succeeds(f"test -s {state}/generation")
        assert agent.succeed(f"stat -c '%a %U' {state}").strip() == "700 root"
        assert agent.succeed(f"stat -c '%a %U' {state}/credential").strip() == "600 root"
        assert agent.succeed(f"cat {state}/credential").strip() == "${credential}"
        assert agent.succeed(f"cat {state}/generation").strip() == "7"

    with subtest("its first frame is a hello with the generation and its build"):
        wait_for("the hello", lambda event: event["kind"] == "frame" and event["connection"] == 1)
        frame = next(event for event in seen() if event["kind"] == "frame")["frame"]
        assert frame["frame"] == "hello", frame
        hello = frame["hello"]
        assert hello["generation"] == 7, hello
        assert hello["protocol"] == 4, hello
        assert hello["build"]["version"] == "${version}", hello
        # The image's revision (the flake's rev, or its `-dirty` rev).
        assert hello["build"]["commit"] == "${revision}", hello
        assert agent.succeed("cat /etc/macro/revision") == "${revision}\n"
        assert hello["capabilities"] == [
            "agentDeliver", "agentRemove", "runtimeInstall", "runtimeUpdate", "runtimeStatus",
            "homeRebuild", "screenTake", "screenRelease", "screenIdentify", "clipboardCheck",
            "browserLease", "browserNone",
        ], hello
        assert hello["runtime"] is None, hello

    with subtest("it pings, and dials again with the same credential when replaced"):
        wait_for("a ping", lambda event: event["kind"] == "ping" and event["connection"] == 1)
        wait_for("a second hello", lambda event: event["kind"] == "frame" and event["connection"] == 2)
        assert len([event for event in seen() if event["kind"] == "claim"]) == 1, seen()
        agent.succeed("systemctl is-active --quiet teammate-guest.service")

    with subtest("it answers the runtime's status: none"):
        assert outcome("${ids.status}") == {"area": "runtime", "outcome": "selected", "version": None}, seen()

    with subtest("an install selects the first runtime and starts the waiting agent"):
        result = outcome("${ids.install}")
        assert result == {"area": "runtime", "outcome": "finished", "result": {"outcome": "applied"}, "from": None}, result
        assert selection() == "${versions.install}", selection()
        agent.wait_until_succeeds("test -s /run/macro-agent-runtime/receipts/ready")
        assert ready_runtime() == f"${versions.install}:{digest}", ready_runtime()

    with subtest("an update downloads, drains, switches and restarts the agent ready"):
        result = outcome("${ids.applied}")
        assert result == {"area": "runtime", "outcome": "finished", "result": {"outcome": "applied"}, "from": "${versions.install}"}, result
        steps = progress("${ids.applied}")
        assert steps == [
            {"area": "runtime", "progress": "replacing", "from": "${versions.install}"},
            {"area": "runtime", "progress": "fenced"},
            {"area": "runtime", "progress": "restarted"},
        ], steps
        assert selection() == "${versions.applied}", selection()
        assert ready_runtime() == f"${versions.applied}:{digest}", ready_runtime()
        agent.succeed(f"test ! -e {bundles}/transaction.json && test ! -e /run/macro-agent-runtime/fence")
        assert agent.succeed(f"stat -c '%a %U' {bundles}/${versions.applied}/template.json").strip() == "444 root"

    with subtest("an applied update keeps a retired runtime a process still runs from"):
        # The fake agent's child, working in the installed runtime's bundle.
        agent.succeed("pgrep -u macro -f hold-retired-runtime")
        agent.succeed(f"test -d {bundles}/${versions.install}")
        agent.succeed(f"test -d {bundles}/${versions.applied}")

    with subtest("once that process exits, a later transaction prunes the runtime"):
        agent.succeed("pkill -u macro -f hold-retired-runtime")
        agent.wait_until_succeeds(f"test ! -e {bundles}/${versions.install}", timeout=900)
        agent.succeed(f"test -d {bundles}/${versions.applied}")

    with subtest("a digest mismatch is refused and changes nothing"):
        result = outcome("${ids.digest}")
        assert result == {"area": "runtime", "outcome": "finished", "result": {"outcome": "refused", "reason": "digestMismatch"}, "from": "${versions.applied}"}, result
        assert selection() == "${versions.applied}", selection()
        agent.succeed(f"test ! -e {bundles}/${versions.digest}")

    with subtest("a candidate that never becomes ready rolls back"):
        result = outcome("${ids.rollback}")
        assert result == {"area": "runtime", "outcome": "finished", "result": {"outcome": "rolledBack"}, "from": "${versions.applied}"}, result
        assert selection() == "${versions.applied}", selection()
        assert ready_runtime() == f"${versions.applied}:{digest}", ready_runtime()

    with subtest("another install is refused while the agent runs"):
        result = outcome("${ids.reinstall}")
        assert result == {"area": "runtime", "outcome": "finished", "result": {"outcome": "refused", "reason": "agentRunning"}, "from": None}, result

    with subtest("a transaction interrupted by the daemon's death is rolled back at its next start"):
        agent.wait_until_succeeds(f"test \"$(readlink {bundles}/current)\" = ${versions.interrupted}", timeout=900)
        agent.succeed("systemctl kill --signal=KILL teammate-guest.service")
        agent.wait_until_succeeds(f"test ! -e {bundles}/transaction.json", timeout=900)
        assert selection() == "${versions.applied}", selection()
        agent.succeed("test ! -e /run/macro-agent-runtime/fence")
        # The agent restarted on the restored runtime, and is ready.
        receipt = json.loads(agent.succeed("cat /run/macro-agent-runtime/receipts/ready"))
        invocation = agent.succeed("systemctl show -P InvocationID macro-agent").strip()
        assert receipt["invocation"] == invocation, (receipt, invocation)
        assert receipt["runtime"] == f"${versions.applied}:{digest}", receipt
        agent.wait_for_unit("teammate-guest.service")
        wait_for("a third hello", lambda event: event["kind"] == "frame" and event["connection"] == 3)
        # Restarted, the daemon reports its selection.
        hello = next(event["frame"]["hello"] for event in seen() if event["kind"] == "frame" and event["connection"] == 3)
        assert hello["runtime"] == "${versions.applied}", hello

    def send_agent_command(name):
        agent.succeed(f"${pkgs.curl}/bin/curl -fsS -X POST http://127.0.0.1:${toString harnessPort}/test/agent/{name}")

    def invocation():
        return agent.succeed("systemctl show -P InvocationID macro-agent").strip()

    agent_env = "/var/lib/macrod/agent.env"
    delivered_agent_env = 'MACRO_AGENT_NAME="Ada"\nMACRO_API_KEY="mak_fixture"\n'

    with subtest("a deliver installs the environment and restarts the agent"):
        before = invocation()
        send_agent_command("deliver")
        assert outcome("${ids.deliver}") == {"area": "agent", "outcome": "delivered"}, seen()
        assert agent.succeed(f"cat {agent_env}") == delivered_agent_env
        assert agent.succeed(f"stat -c '%U %G %a' {agent_env}").strip() == "macro macro 600"
        agent.succeed("test -z \"$(ls -A /var/lib/macrod | grep staged)\"")
        # The agent's path unit restarts it on the new file.
        agent.wait_until_succeeds(f"test \"$(systemctl show -P InvocationID macro-agent)\" != {before}", timeout=120)
        agent.wait_for_unit("macro-agent.service")

    with subtest("a malformed deliver changes nothing"):
        send_agent_command("refused")
        result = outcome("${ids.refused}")
        assert result == {"area": "agent", "outcome": "refused", "reason": "malformed"}, result
        assert agent.succeed(f"cat {agent_env}") == delivered_agent_env
        # No outcome, span or log carries a value.
        agent.fail("grep -rq mak_other /home/.system/teammate-guest")
        agent.fail("journalctl -u teammate-guest.service | grep -q -e mak_fixture -e mak_other")

    published = "/run/macro-browser-net-public/browser.json"
    configuration = "/run/macro-browser-net-config/forwarder.json"
    sandboxed = "setpriv --reuid=macro --regid=macro-agent --clear-groups"
    via_forwarder = "${pkgs.curl}/bin/curl -fsS --max-time 10 --proxy http://127.0.0.1:18118 http://site.test:${toString sitePort}/"
    tunnels = "journalctl -o cat -u test-pool.service | grep -c 'pool ${toString poolPort} tunnel site.test' || true"

    def events_of(kind):
        return [frame["event"] for frame in frames() if frame["frame"] == "event" and frame["event"]["event"] == kind]

    def forwarder_active():
        return agent.succeed("systemctl is-active macro-browser-net.service || true").strip() == "active"

    with subtest("a lease starts gost as its own user, probed through the pool, and publishes the browser's network"):
        agent.wait_for_open_port(${toString poolPort})
        agent.wait_for_open_port(${toString sitePort})
        send_agent_command("lease")
        assert outcome("${ids.lease}") == {"area": "browser", "outcome": "residential"}, seen()
        assert forwarder_active()
        gost = agent.succeed("systemctl show -P MainPID macro-browser-net.service").strip()
        assert agent.succeed(f"stat -c %U /proc/{gost}").strip() == "macro-browser-net"
        # The probe went through the pool to the gateway.
        agent.succeed("journalctl -o cat -u test-pool.service | grep -F 'pool ${toString poolPort} tunnel gateway.test:${toString sitePort}'")
        # What the browser runs on: root's, world-readable, no credential.
        assert agent.succeed(f"stat -c '%U %a' {published}").strip() == "root 644"
        assert json.loads(agent.succeed(f"cat {published}")) == {
            "mode": "residential", "country": "DE", "timeZone": "Europe/Berlin", "locale": "de-DE", "bypass": ["macro.test"],
        }
        # Chromium's port reaches the pool through gost.
        before = int(agent.succeed(tunnels).strip())
        assert "where:" in agent.succeed(via_forwarder)
        agent.succeed(f"[ $({tunnels}) -gt {before} ]")

    with subtest("the proxy's sign-in is root's and gost's alone"):
        assert agent.succeed(f"stat -c '%U %a' {configuration}").strip() == "root 600"
        agent.succeed(f"grep -q 'pool-pas[s]' {configuration}")
        agent.fail(f"{sandboxed} cat {configuration}")
        agent.fail(f"{sandboxed} ls /run/macro-browser-net")
        agent.fail(f"{sandboxed} ls /run/credentials/macro-browser-net.service")
        agent.fail(f"{sandboxed} grep -qs 'pool-pas[s]' {published}")
        # Not in an outcome, a stored outcome, an argument or a log.
        agent.fail("grep -q 'pool-pas[s]' ${events}")
        agent.fail("grep -rq 'pool-pas[s]' /home/.system/teammate-guest")
        agent.fail("grep -l 'pool-pas[s]' /proc/[0-9]*/cmdline")
        agent.fail("journalctl -b | grep 'pool-pas[s]'")

    with subtest("a lease whose pool is down falls back to direct, stops gost and says so"):
        send_agent_command("leaseDown")
        result = outcome("${ids.leaseDown}")
        assert result["outcome"] == "fallback", result
        fallback = result["fallback"]
        assert (fallback["reason"], fallback["proxyId"], fallback["generation"]) == ("probeFailed", "${proxyId}", 4), fallback
        assert {"event": "browserFallback", "fallback": fallback} in events_of("browserFallback"), frames()
        assert not forwarder_active()
        agent.fail(f"test -e {configuration}")
        assert json.loads(agent.succeed(f"cat {published}"))["reason"] == "probeFailed"
        agent.succeed("journalctl -u teammate-guest.service -o cat | grep -F 'browser network: direct fallback reason=probeFailed failure='")

    with subtest("a lease the harness stops renewing falls back when it runs out"):
        send_agent_command("leaseShort")
        assert outcome("${ids.leaseShort}") == {"area": "browser", "outcome": "residential"}, seen()
        wait_for("the lease running out", lambda event: event["kind"] == "frame" and event["frame"]["frame"] == "event"
                 and event["frame"]["event"].get("fallback", {}).get("generation") == 5)
        agent.wait_until_succeeds("! systemctl is-active --quiet macro-browser-net.service")
        published_part = json.loads(agent.succeed(f"cat {published}"))
        assert (published_part["reason"], published_part["failure"]) == ("unreachable", "expired"), published_part

    with subtest("none stops gost and publishes direct, reporting the bytes gost moved"):
        send_agent_command("leaseAgain")
        assert outcome("${ids.leaseAgain}") == {"area": "browser", "outcome": "residential"}, seen()
        agent.succeed(via_forwarder)
        send_agent_command("none")
        assert outcome("${ids.none}") == {"area": "browser", "outcome": "direct"}, seen()
        assert not forwarder_active()
        assert json.loads(agent.succeed(f"cat {published}")) == {
            "mode": "direct", "reason": "noResidentialIp", "failure": None, "fallback": None,
        }
        assert any(event["totalBytes"] > 0 for event in events_of("browserUsage")), frames()
        agent.fail("${pkgs.curl}/bin/curl -fsS --max-time 5 --proxy http://127.0.0.1:18118 http://site.test:${toString sitePort}/")

    with subtest("gost never outlives the daemon"):
        send_agent_command("leaseLast")
        assert outcome("${ids.leaseLast}") == {"area": "browser", "outcome": "residential"}, seen()
        agent.succeed("systemctl restart teammate-guest.service")
        agent.fail("systemctl is-active --quiet macro-browser-net.service")
        # The new daemon starts with nothing published, until the harness
        # pushes the lease again.
        agent.wait_until_succeeds(f"test ! -e {published}")
        wait_for("a fourth hello", lambda event: event["kind"] == "frame" and event["connection"] == 4)

    with subtest("a remove deletes the environment, unpublishes the network and leaves the agent stopped"):
        send_agent_command("remove")
        assert outcome("${ids.remove}") == {"area": "agent", "outcome": "removed"}, seen()
        agent.succeed(f"test ! -e {agent_env} && test ! -e {published}")
        agent.wait_until_fails("systemctl is-active --quiet macro-agent.service", timeout=120)
        # Its path unit's restart finds no agent.env: it stays stopped.
        agent.succeed("systemctl start macro-agent-restart.service")
        agent.fail("systemctl is-active --quiet macro-agent.service")

    agent_state = "/home/macro/agent/state"
    gate = "/run/macro-agent-screen/driver"

    with subtest("a take-over shuts the display gate and tells the agent"):
        send_agent_command("take")
        assert outcome("${ids.take}") == {"area": "screen", "outcome": "taken"}, seen()
        assert agent.succeed(f"stat -c '%U %a' {gate}").strip() == "macro 644"
        assert agent.succeed(f"cat {agent_state}/screen-driver") == "human:${drive}:${toString takenAtMs}\n"
        record = json.loads(agent.succeed(f"cat {agent_state}/screen-drive.json"))
        assert record == {"driveId": "${drive}", "driver": {"name": "Driver Name"}, "takenAt": "2025-12-05T00:00:00Z"}, record
        for name in ["screen-driver", "screen-drive.json"]:
            assert agent.succeed(f"stat -c '%U %a' {agent_state}/{name}").strip() == "macro 644"

    with subtest("its hand-back tells the agent and opens the gate"):
        send_agent_command("release")
        assert outcome("${ids.release}") == {"area": "screen", "outcome": "released"}, seen()
        agent.succeed(f"test ! -e {gate} && test ! -e {agent_state}/screen-driver")
        record = json.loads(agent.succeed(f"cat {agent_state}/screen-drive.json"))
        assert record["returnedAt"] == "2025-12-05T00:01:01Z" and record["note"] == "all yours", record
        # Neither the driver's name nor the note is in a span or log.
        agent.fail("journalctl -u teammate-guest.service | grep -q -e 'Driver Name' -e 'all yours'")

    with subtest("an identify writes the harness id the captcha's take-over link reads"):
        send_agent_command("identify")
        assert outcome("${ids.identify}") == {"area": "screen", "outcome": "identified"}, seen()
        assert agent.succeed(f"cat {agent_state}/harness-id") == "${harnessId}\n"
        assert agent.succeed(f"stat -c '%U %a' {agent_state}/harness-id").strip() == "macro 644"

    with subtest("a clipboard check reads the agent's secret marks"):
        marks = f"{agent_state}/shared/clipboard-secrets"
        agent.succeed(f"{as_agent} sh -c 'mkdir -p {marks} && echo 999999999999 > {marks}/1'")
        send_agent_command("held")
        assert outcome("${ids.held}") == {"area": "clipboard", "outcome": "secret"}, seen()
        agent.succeed(f"rm {marks}/1")
        send_agent_command("clear")
        assert outcome("${ids.clear}") == {"area": "clipboard", "outcome": "clear"}, seen()

    with subtest("a home rebuild with nothing to switch to says so"):
        # No generation (home-activate wrote `none`): nothing runs.
        send_agent_command("rebuild")
        assert outcome("${ids.rebuild}") == {"area": "home", "outcome": "noConfiguration"}, seen()
        # After a failed switch the image's rebuild runs again, and finds no
        # home/flake.nix in the brain.
        started = "systemctl show -P ExecMainStartTimestampMonotonic macro-home-rebuild"
        before = agent.succeed(started).strip()
        agent.succeed(f"{as_agent} sh -c 'echo switch-failed > /home/macro/agent/.local/state/macro-home/status'")
        send_agent_command("rebuildFailed")
        assert outcome("${ids.rebuildFailed}") == {"area": "home", "outcome": "noConfiguration"}, seen()
        assert agent.succeed(started).strip() != before

    with subtest("acked outcomes are gone from the state"):
        agent.wait_until_succeeds(f"test -z \"$(ls -A {state}/outcomes)\"")

    with subtest("the agent's sandbox can't see the daemon's state"):
        agent.wait_for_unit("macro-agent-display.service")
        pid = agent.succeed("systemctl show macro-agent-display.service --property=MainPID --value").strip()
        agent.fail(f"nsenter -t {pid} -m -- test -e {state}/credential")
        agent.fail(f"nsenter -t {pid} -m -- cat {state}/credential")
        agent.succeed(f"systemctl show macro-agent.service --property=InaccessiblePaths --value | grep -q {state}")

    home_status = "/home/macro/agent/.local/state/macro-home/status"

    def hello_after_restart(connection):
        agent.succeed("systemctl restart teammate-guest.service")
        # A read that blocked would hold the hello back past this.
        wait_for(f"hello {connection}", lambda event: event["kind"] == "frame" and event["connection"] == connection, timeout=120)
        return next(event["frame"]["hello"] for event in seen() if event["kind"] == "frame" and event["connection"] == connection)

    with subtest("a Home Manager status planted as a FIFO never holds the hello back"):
        agent.succeed(f"{as_agent} sh -c 'rm -f {home_status} && mkfifo {home_status}'")
        hello = hello_after_restart(5)
        assert hello["home"] == "noGeneration", hello
        assert hello["build"]["commit"] == "${revision}", hello

    with subtest("a Home Manager status planted as a symlink is not followed"):
        # A file only root can read, which says `active`.
        agent.succeed("echo active > /root/planted-status && chmod 600 /root/planted-status")
        agent.succeed(f"{as_agent} sh -c 'rm -f {home_status} && ln -s /root/planted-status {home_status}'")
        hello = hello_after_restart(6)
        assert hello["home"] == "noGeneration", hello
        # A regular file is read again.
        agent.succeed(f"{as_agent} sh -c 'rm -f {home_status} && echo active > {home_status}'")
        hello = hello_after_restart(7)
        assert hello["home"] == "active", hello
  '';
}
