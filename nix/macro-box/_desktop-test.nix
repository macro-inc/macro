# Drives an agent teammate's desktop as the agent would: through the
# computer-use-linux MCP server it is configured with, started under the
# same bubblewrap prefix the agent's tools run in on a computer. The server's
# doctor must find the desktop ready; then it uses the browser's own address
# bar and the system file picker for an upload, and checks each result
# through Chromium's DevTools, not through the tool that acted. Last, it
# uses a native app (the image's text editor) the agent opened.
{
  pkgs,
  guest,
  macrod,
  harnessd,
  teammateGuest,
}:
let
  inherit (pkgs) lib;
  # A page with one file input, which names the file it was given in its
  # title, and the file to give it.
  proof = pkgs.runCommand "desktop-proof" { } ''
    mkdir -p $out
    cat > $out/upload.html <<'HTML'
    <!doctype html>
    <title>waiting</title>
    <input id="file" type="file" aria-label="Proof file"
      onchange="document.title = 'picked ' + this.files[0].name + ' ' + this.files[0].size">
    HTML
    printf 'teammate desktop proof\n' > $out/proof.txt
  '';
in
pkgs.testers.runNixOSTest {
  name = "macro-box-desktop";
  # The guest sets nixpkgs.config (its unfree allowances).
  node.pkgsReadOnly = false;
  nodes.agent =
    { config, ... }:
    {
      imports = [ guest ];
      macro.box = {
        inherit macrod;
        harnessd.package = harnessd;
        agent.guest.package = teammateGuest;
        agentMode = true;
        dataDisk = null;
        claudeCode = pkgs.writeShellScriptBin "claude" "env";
        claudeCodeFirstRunSeed = false;
      };
      virtualisation.memorySize = 4096;
      virtualisation.cores = 4;
      virtualisation.diskSize = 4096;
      environment.etc."macro-box-test/mcp-servers.json".text = builtins.toJSON config.macro.box.agent.mcpServers;
    };

  testScript =
    { nodes, ... }:
    let
      server = nodes.agent.macro.box.agent.mcpServers.computer-use-linux;
      openboxConfigDirs = nodes.agent.systemd.services.macro-agent-openbox.environment.XDG_CONFIG_DIRS;
      serverEnv = lib.concatStringsSep " " (
        lib.mapAttrsToList (name: value: "${name}=${lib.escapeShellArg value}") server.env
      );
    in
    ''
      import json

      agent.wait_for_unit("multi-user.target")
      for unit in ["macro-agent-display", "macro-agent-openbox", "macro-agent-bus", "macro-agent-browser"]:
          agent.wait_for_unit(f"{unit}.service")
      agent.wait_for_open_port(9223)

      # The agent's view: its desktop units' mount namespace (only :1 in
      # /tmp), macro's uid with the agent's group, its desktop environment,
      # and the bubblewrap prefix the agent's tools and MCP servers run under
      # (the runtime's behavior/context/startup.ts `hiding`, which hides only
      # the unit's own credentials directory; this hides all of them).
      display_pid = agent.succeed("systemctl show macro-agent-display.service --property=MainPID --value").strip()
      sandboxed = "setpriv --reuid=macro --regid=macro-agent --clear-groups env HOME=/home/macro/agent DISPLAY=:1 XDG_RUNTIME_DIR=/run/macro-agent DBUS_SESSION_BUS_ADDRESS=unix:path=/run/macro-agent/bus PULSE_SERVER=unix:/run/macro-agent/pulse/native"
      bwrap = "${pkgs.bubblewrap}/bin/bwrap --dev-bind / / --tmpfs /run/credentials --"
      as_agent = f"nsenter -t {display_pid} -m -- {sandboxed} {bwrap}"

      agent.wait_until_succeeds(f"{as_agent} ${pkgs.systemd}/bin/busctl --user get-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled | grep -Fx 'b true'")

      with subtest("the desktop server's doctor finds the agent's desktop ready"):
          # As the server runs: its configured command and environment. The
          # desktop units only start in order, so Openbox may not manage
          # windows yet on the first ask.
          import time
          for attempt in range(30):
              report = json.loads(agent.succeed(f"{as_agent} env ${serverEnv} ${server.command} doctor"))
              readiness = report["readiness"]
              if readiness["blockers"] == []:
                  break
              time.sleep(2)
          print(json.dumps(readiness, indent=2))
          for able in ["can_build_accessibility_tree", "can_query_windows", "can_focus_windows", "can_send_development_input"]:
              assert readiness[able], (able, readiness)
          assert readiness["blockers"] == [], readiness

      with subtest("Openbox's menu lists only apps the agent's desktop ships"):
          import shlex
          import xml.etree.ElementTree as ElementTree
          config_dirs = "${openboxConfigDirs}"
          openbox_pid = agent.succeed("systemctl show macro-agent-openbox.service --property=MainPID --value").strip()
          environ = agent.succeed(f"tr '\\0' '\\n' < /proc/{openbox_pid}/environ").splitlines()
          assert f"XDG_CONFIG_DIRS={config_dirs}" in environ, "Openbox runs without the agent's menu"
          menu = ElementTree.fromstring(agent.succeed(f"cat {config_dirs.split(':')[0]}/openbox/menu.xml"))
          commands = [(element.text or "").strip() for element in menu.iter("{http://openbox.org/3.4/menu}execute")]
          assert commands, "Openbox's menu lists no apps"
          assert all(commands), f"an Openbox menu item starts nothing: {commands}"
          for command in commands:
              agent.succeed(f"{as_agent} sh -c {shlex.quote('command -v ' + command.split()[0])}")

      with subtest("the desktop tools drive the browser's address bar and the system file picker"):
          # The file to upload, in a small directory the browser's /tmp shares.
          agent.succeed(f"{as_agent} sh -c 'mkdir -p /tmp/desktop-proof && cp ${proof}/proof.txt /tmp/desktop-proof/'")
          print(agent.succeed(
              f"{as_agent} ${pkgs.python3}/bin/python3 ${./files/test-desktop-drive.py}"
              " /etc/macro-box-test/mcp-servers.json"
              " file://${proof}/upload.html /tmp/desktop-proof/proof.txt",
              timeout=300,
          ))

      with subtest("the desktop tools use a native app the agent opened"):
          # Started with only what the agent gives its children once its
          # runtime passes the desktop's bus and accessibility settings on
          # (@macro-inc/teammate's behavior/context/children.ts `baseline`,
          # #12604); without them an app draws on the screen but has no tree.
          child = (
              f"nsenter -t {display_pid} -m -- setpriv --reuid=macro --regid=macro-agent --clear-groups {bwrap}"
              " env -i PATH=/run/current-system/sw/bin HOME=/home/macro/agent LANG=C.UTF-8 DISPLAY=:1"
              " XDG_RUNTIME_DIR=/run/macro-agent DBUS_SESSION_BUS_ADDRESS=unix:path=/run/macro-agent/bus"
              " GSETTINGS_SCHEMA_DIR=${server.env.GSETTINGS_SCHEMA_DIR} ACCESSIBILITY_ENABLED=1"
          )
          # An existing file, so Ctrl+S saves it rather than asking where.
          agent.succeed(f"{child} touch /tmp/note.txt")
          agent.succeed(f"{child} sh -c 'mousepad /tmp/note.txt >/tmp/mousepad.log 2>&1 &'")
          print(agent.succeed(
              f"{as_agent} ${pkgs.python3}/bin/python3 ${./files/test-desktop-app.py}"
              " /etc/macro-box-test/mcp-servers.json /tmp/note.txt /tmp/mousepad.log",
              timeout=300,
          ))
    '';
}
