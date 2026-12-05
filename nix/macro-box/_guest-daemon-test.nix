# The teammate guest daemon (`teammates_admin guest serve`) on an agent
# teammate's computer, against a fake harness on loopback that speaks the
# claim and the socket as the contract says: it claims a credential for the
# enrollment's generation and stores it root-only, says hello on the
# socket, pings, dials again when another socket replaces it (4409), and
# the agent's sandbox can't see its state. On the second socket it asks for
# the runtime's status and an update, which the image's real updater runs
# through systemd and refuses (this computer's agent has no baseline).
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
  statusId = "0193f0c4-5b6a-7c00-8d2e-00000000a001";
  updateId = "0193f0c4-5b6a-7c00-8d2e-00000000a002";
  bundleVersion = "0123456789abcdef0123456789abcdef01234567";
  # A well-formed request for the deployed runtime bucket, which the
  # updater accepts when the enrollment names no bucket.
  bundle = {
    version = bundleVersion;
    digest = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    url = "https://macro-nix-cache.s3.us-east-1.amazonaws.com/agent-runtime-bundles/${bundleVersion}/runtime.tar.zst?X-Amz-Signature=abc";
  };
  enrollment = pkgs.writeText "enrollment.json" (
    builtins.toJSON {
      computer_id = computerId;
      generation = 7;
      pairing_id = "0193f0c4-5b6a-7c00-8d2e-000000000001";
      device_secret = "mhds_device";
      name = "test computer";
      deployment = {
        agent_harness_url = "http://127.0.0.1:${toString harnessPort}";
        document_storage_url = "http://127.0.0.1:${toString harnessPort}";
        app_url = "http://127.0.0.1:${toString harnessPort}";
        egress_url = "http://127.0.0.1:${toString harnessPort}";
      };
      role = "agent";
      guest_secret = secret;
    }
  );
  # The harness's side of the contract: the claim answers one credential,
  # and the socket accepts it as a bearer. The first connection is replaced
  # (4409) once it has pinged; later ones stay, and the second sends a status
  # and an update command. Every outcome is acked. Every request is a line
  # in `events`.
  fakeHarness =
    pkgs.writers.writePython3 "fake-harness"
      {
        libraries = [ pkgs.python3Packages.aiohttp ];
        # The credential is longer than a line.
        flakeIgnore = [ "E501" ];
      }
      ''
        import json

        from aiohttp import WSMsgType, web

        CREDENTIAL = "${credential}"
        COMMANDS = [
            {"id": "${statusId}", "command": {"area": "runtime", "command": "status"}},
            {"id": "${updateId}", "command": {"area": "runtime", "command": "update", "bundle": json.loads('${builtins.toJSON bundle}')}},
        ]
        connections = 0


        def record(event):
            with open("${events}", "a") as log:
                log.write(json.dumps(event) + "\n")


        async def claim(request):
            record({
                "kind": "claim",
                "computer": request.match_info["computer"],
                "body": await request.json(),
            })
            return web.json_response({"credential": CREDENTIAL})


        async def socket(request):
            global connections
            if request.headers.get("Authorization") != f"Bearer {CREDENTIAL}":
                return web.Response(status=401)
            connections += 1
            connection = connections
            ws = web.WebSocketResponse(autoping=False)
            await ws.prepare(request)
            async for message in ws:
                if message.type == WSMsgType.TEXT:
                    frame = json.loads(message.data)
                    record({
                        "kind": "frame",
                        "connection": connection,
                        "frame": frame,
                    })
                    if frame["frame"] == "hello" and connection == 2:
                        for command in COMMANDS:
                            await ws.send_json({
                                "frame": "command",
                                "envelope": {
                                    "id": command["id"],
                                    "traceparent": None,
                                    "deadlineMs": 600000,
                                    "command": command["command"],
                                },
                            })
                    elif frame["frame"] == "outcome":
                        await ws.send_json({"frame": "ack", "id": frame["id"]})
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
        ])
        web.run_app(app, host="127.0.0.1", port=${toString harnessPort})
      '';
in
pkgs.testers.runNixOSTest {
  name = "macro-box-guest";
  # The guest sets nixpkgs.config (its unfree allowances).
  node.pkgsReadOnly = false;
  nodes.agent = {
    imports = [ guest ];
    macro.box = {
      inherit macrod;
      harnessd.package = harnessd;
      agentMode = true;
      dataDisk = null;
      claudeCode = pkgs.writeShellScriptBin "claude" "env";
      claudeCodeFirstRunSeed = false;
      agent.guest = {
        enable = true;
        package = teammateGuest;
      };
    };
    virtualisation.memorySize = 4096;
    virtualisation.cores = 4;

    systemd.services.fake-harness = {
      wantedBy = [ "multi-user.target" ];
      before = [ "teammate-guest.service" ];
      serviceConfig = {
        ExecStart = fakeHarness;
        StateDirectory = "fake-harness";
      };
    };
  };

  testScript = ''
    import json

    state = "/home/.system/teammate-guest"

    def seen():
        return [json.loads(line) for line in agent.succeed("cat ${events} || true").splitlines()]

    def wait_for(description, predicate):
        def check(_):
            return any(predicate(event) for event in seen())
        agent.log(f"waiting for {description}")
        retry(check, timeout_seconds=300)

    agent.wait_for_unit("multi-user.target")
    agent.wait_for_open_port(${toString harnessPort})

    with subtest("without an enrollment the daemon waits"):
        agent.wait_for_unit("teammate-guest.service")
        agent.fail(f"test -e {state}/credential")
        assert seen() == [], seen()

    with subtest("it claims a credential for the enrollment's generation"):
        agent.succeed("install -d -m 0755 /run/macro")
        agent.succeed("install -m 0600 ${enrollment} /run/macro/enrollment.json")
        wait_for("the claim", lambda event: event["kind"] == "claim")
        claim = next(event for event in seen() if event["kind"] == "claim")
        assert claim["computer"] == "${computerId}", claim
        assert claim["body"] == {"generation": 7, "secret": "${secret}"}, claim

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
        assert hello["protocol"] == 1, hello
        assert hello["build"]["version"] == "${version}", hello
        assert hello["capabilities"] == ["runtimeUpdate", "runtimeStatus"], hello
        assert hello["runtime"] is None, hello

    with subtest("it pings, and dials again with the same credential when replaced"):
        wait_for("a ping", lambda event: event["kind"] == "ping" and event["connection"] == 1)
        wait_for("a second hello", lambda event: event["kind"] == "frame" and event["connection"] == 2)
        assert len([event for event in seen() if event["kind"] == "claim"]) == 1, seen()
        agent.succeed("systemctl is-active --quiet teammate-guest.service")

    def outcome(id):
        frames = [event["frame"] for event in seen() if event["kind"] == "frame"]
        return next(frame["outcome"] for frame in frames if frame["frame"] == "outcome" and frame["id"] == id)

    with subtest("it answers the runtime's status: the image's own"):
        wait_for("the status outcome", lambda event: event["kind"] == "frame" and event["frame"].get("id") == "${statusId}")
        assert outcome("${statusId}") == {"area": "runtime", "outcome": "selected", "version": None}, seen()

    with subtest("it runs the updater through systemd, which refuses without a baseline"):
        wait_for(
            "the update outcome",
            lambda event: event["kind"] == "frame" and event["frame"]["frame"] == "outcome" and event["frame"]["id"] == "${updateId}",
        )
        assert outcome("${updateId}") == {"area": "runtime", "outcome": "finished", "result": "refused", "from": "image"}, seen()
        progress = [
            event["frame"]["progress"] for event in seen()
            if event["kind"] == "frame" and event["frame"]["frame"] == "progress" and event["frame"]["id"] == "${updateId}"
        ]
        assert progress == [{"area": "runtime", "progress": "replacing", "from": "image"}], progress
        # Acked outcomes are gone from the state.
        agent.wait_until_succeeds(f"test -z \"$(ls -A {state}/outcomes)\"")
        agent.succeed("systemctl is-active --quiet teammate-guest.service")

    with subtest("the agent's sandbox can't see the daemon's state"):
        agent.wait_for_unit("macro-agent-display.service")
        pid = agent.succeed("systemctl show macro-agent-display.service --property=MainPID --value").strip()
        agent.fail(f"nsenter -t {pid} -m -- test -e {state}/credential")
        agent.fail(f"nsenter -t {pid} -m -- cat {state}/credential")
        agent.succeed(f"systemctl show macro-agent.service --property=InaccessiblePaths --value | grep -q {state}")
  '';
}
