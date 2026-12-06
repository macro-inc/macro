# A teammate's own tools with Home Manager (`_home.nix`), as the teammate
# uses them: the starter's `home/` in its brain checkout, `home-manager
# switch --flake` run in its sandbox's view of the machine, generations,
# rollback by activating an older one, a reboot, and an image update after
# which the computer switches to the brain's configuration again itself.
#
# The VM has no network, so the two generations the test switches to are
# built on the host from the same inputs (this repository's nixpkgs and Home
# Manager, the image's `macro-base`) and put in the VM's store: the switch
# inside evaluates the brain's flake through the image's registry and finds
# them already built. A derivation that differed would need a build, which
# fails offline, so the test also proves the brain's flake evaluates to
# exactly the image's nixpkgs.
{
  pkgs,
  guest,
  macrod,
  harnessd,
  teammateGuest,
  homeManager,
}:
let
  inherit (pkgs) lib;
  starterHome = ../../packages/starter-agent/home;
  # The starter's home.nix with these packages, and without macro-base's
  # tools when `tools` is false.
  homeWith =
    { packages, tools }:
    pkgs.writeText "home.nix" ''
      { pkgs, ... }:
      {
        home.stateVersion = "26.11";
        home.packages = [ ${lib.concatMapStringsSep " " (name: "pkgs.${name}") packages} ];
        ${lib.optionalString (!tools) "macro.base.packages = [ ];"}
      }
    '';
  # What `home-manager switch` builds for that home.nix through the brain's
  # flake (`home/flake.nix`): the generation, and the news it checks first.
  generationWith =
    base: home:
    let
      configuration = homeManager.lib.homeManagerConfiguration {
        pkgs = homeManager.inputs.nixpkgs.legacyPackages.${pkgs.stdenv.hostPlatform.system};
        modules = [
          "${base}"
          "${homeWith home}"
        ];
      };
    in
    [
      configuration.activationPackage
      configuration.config.news.json.output
    ];
  first = {
    packages = [ "hello" ];
    tools = true;
  };
  second = {
    packages = [
      "hello"
      "cowsay"
    ];
    tools = false;
  };
in
pkgs.testers.runNixOSTest {
  name = "macro-box-home";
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
      virtualisation.diskSize = 8192;
      # What the switches build lands on the VM's disk, so it survives the
      # reboot as it does on a computer's root disk.
      virtualisation.writableStoreUseTmpfs = false;
      virtualisation.additionalPaths =
        generationWith config.macro.box.home.base first ++ generationWith config.macro.box.home.base second;
    };

  testScript = ''
    import json
    import shlex

    home = "/home/macro/agent"
    workspace = f"{home}/workspace"
    status = f"{home}/.local/state/macro-home/status"
    activations = f"{home}/.local/state/macro-home/activations.jsonl"

    def boot():
        agent.wait_for_unit("multi-user.target")
        agent.wait_for_unit("macro-home-activate.service")
        agent.wait_for_unit("macro-agent-display.service")

    # A command in the agent's sandbox: its desktop units' mount namespace
    # (ProtectSystem=strict, only its own home of /home), macro with the
    # agent's group, and the PATH its unit gives it.
    def as_agent(command, check=True):
        pid = agent.succeed("systemctl show macro-agent-display.service --property=MainPID --value").strip()
        path = agent.succeed("systemctl show macro-agent.service --property=Environment --value | tr ' ' '\\n' | sed -n 's/^PATH=//p'").strip()
        line = (
            f"nsenter -t {pid} -m -- setpriv --reuid=macro --regid=macro-agent --clear-groups "
            f"env -i HOME={home} USER=macro PATH={path} bash -c {shlex.quote(command)}"
        )
        return agent.succeed(line) if check else agent.execute(line)

    def brain(packages_file):
        as_agent(f"cp {packages_file} {workspace}/home/home.nix && git -C {workspace} commit -qam 'feat(home): change packages'")

    boot()
    with subtest("the agent's PATH has its Home Manager profile after the image's tools"):
        path = as_agent("echo $PATH").strip().split(":")
        assert path.index(f"{home}/.nix-profile/bin") > path.index("/run/current-system/sw/bin"), path

    with subtest("no generation yet"):
        assert agent.succeed(f"cat {status}").strip() == "none"

    with subtest("the brain's home/ as the starter seeds it"):
        as_agent(
            f"mkdir -p {workspace} && cp -r ${starterHome} {workspace}/home && chmod -R u+w {workspace}/home"
            f" && git -C {workspace} init -q -b main"
            f" && git -C {workspace} -c user.name=Ada -c user.email=ada@example.com commit -q --allow-empty -m init"
            f" && git -C {workspace} config user.name Ada && git -C {workspace} config user.email ada@example.com"
            f" && git -C {workspace} add -A && git -C {workspace} commit -qm 'feat(home): seed'"
        )

    with subtest("a package added to home.nix is on PATH after a switch"):
        brain("${homeWith first}")
        as_agent(f"home-manager switch --flake {workspace}/home")
        assert "Hello, world!" in as_agent("hello")
        as_agent("! command -v cowsay")
        # The activation's record, which the runtime exports as a span.
        switched = json.loads(as_agent(f"tail -n 1 {activations}"))
        assert switched["kind"] == "activation" and switched["source"] == "switch", switched
        assert any(name.startswith("hello-") for name in switched["added"]), switched
        assert switched["removed"] == [] and switched["activationMs"] >= 0, switched
        # macro-base's everyday tools come with it.
        assert "tmux" in as_agent("home-manager packages")
        as_agent(f"test -x {home}/.nix-profile/bin/tmux")

    with subtest("a second switch adds another, and drops macro-base's tools"):
        brain("${homeWith second}")
        # As an older runtime's tools run it: without USER.
        as_agent(f"unset USER; home-manager switch --flake {workspace}/home")
        assert "moo" in as_agent("cowsay moo")
        generations = as_agent("home-manager generations").strip().splitlines()
        assert len(generations) == 2, generations
        assert "cowsay" in as_agent("home-manager packages")
        assert "tmux" not in as_agent("home-manager packages")
        # The image's own tmux is still there.
        as_agent(f"test ! -e {home}/.nix-profile/bin/tmux && command -v tmux")

    with subtest("activating the previous generation rolls back"):
        previous = as_agent("home-manager generations").strip().splitlines()[1].split(" -> ")[1]
        as_agent(f"{previous}/activate")
        as_agent("hello && ! command -v cowsay")

    with subtest("a reboot keeps the generation and activates it again"):
        agent.shutdown()
        agent.start()
        boot()
        assert agent.succeed(f"cat {status}").strip() == "active"
        agent.succeed("journalctl -b -u macro-home-activate.service | grep -q 'macro-home: activated home-manager-'")
        as_agent("hello && ! command -v cowsay")

    with subtest("after an image update the computer switches to the brain's configuration again"):
        # An update replaces the root disk, and the store with it: here the
        # generation and the profile its packages are installed in (the
        # packages themselves stay, referenced by older generations).
        profiles = f"{home}/.local/state/nix/profiles"
        generation = agent.succeed(f"readlink -f {profiles}/home-manager").strip()
        profile = agent.succeed(f"readlink -f {profiles}/profile").strip()
        agent.succeed(f"nix-store --delete --ignore-liveness {generation} {profile}")
        agent.shutdown()
        agent.start()
        boot()
        agent.succeed("journalctl -b -u macro-home-activate.service | grep -q 'is not on this image.s disk'")
        # The rebuild switches to what the brain has committed (the second
        # home.nix), not the generation that was rolled back to.
        agent.wait_for_unit("macro-home-rebuild.service")
        agent.succeed("journalctl -b -u macro-home-rebuild.service | grep -q 'macro-home: rebuilt and activated'")
        records = [json.loads(line) for line in as_agent(f"tail -n 2 {activations}").splitlines()]
        assert records[0]["kind"] == "activation" and records[0]["source"] == "rebuild", records
        assert records[1]["kind"] == "rebuild" and records[1]["outcome"] == "rebuilt", records
        assert agent.succeed(f"cat {status}").strip() == "active"
        assert "moo" in as_agent("cowsay moo")
        assert "Hello, world!" in as_agent("hello")

    with subtest("a boot with nothing to rebuild leaves the generation alone"):
        agent.shutdown()
        agent.start()
        boot()
        agent.wait_for_unit("macro-home-rebuild.service")
        assert agent.succeed(f"cat {status}").strip() == "active"
        agent.fail("journalctl -b -u macro-home-rebuild.service | grep -q 'macro-home: rebuilt'")
  '';
}
