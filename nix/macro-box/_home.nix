# A teammate's own tools: Home Manager, native. The teammate keeps its
# configuration in its brain (`home/flake.nix`, `home/home.nix`, seeded by
# packages/starter-agent and brain migration 07) and runs
# `home-manager switch --flake ~/workspace/home` itself. Its flake's inputs
# are the system registry's `nixpkgs`, `home-manager` and `macro-base`
# (Macro's defaults, `_macro-base/`), all this image's, so it builds
# against the image's nixpkgs and downloads nothing but packages. Its
# generations and profile live in its home on the data disk; see AGENTS.md.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.macro.box.home;
  json = pkgs.formats.json { };
  # `default.nix` beside what this image decides.
  base = pkgs.runCommand "macro-base" { } ''
    mkdir $out
    cp ${./_macro-base/default.nix} $out/default.nix
    cp ${
      json.generate "macro-base-settings.json" {
        username = config.users.users.macro.name;
        homeDirectory = cfg.directory;
      }
    } $out/settings.json
  '';
in
{
  options.macro.box.home = {
    homeManager = lib.mkOption {
      type = lib.types.raw;
      description = "The Home Manager flake (this repository's `home-manager` input, following its nixpkgs).";
    };
    base = lib.mkOption {
      type = lib.types.package;
      readOnly = true;
      default = base;
      description = "Macro's defaults, registered as the flake `macro-base`.";
    };
    directory = lib.mkOption {
      type = lib.types.str;
      default = "${config.users.users.macro.home}/agent";
      description = "The home the configuration manages: the teammate's HOME.";
    };
  };

  config = lib.mkIf config.macro.box.agentMode {
    environment.systemPackages = [
      # Home Manager reads USER, which an older teammate runtime's tools
      # don't pass on.
      (pkgs.writeShellScriptBin "home-manager" ''
        export USER="''${USER:-$(id -un)}"
        exec ${cfg.homeManager.packages.${pkgs.stdenv.hostPlatform.system}.home-manager}/bin/home-manager "$@"
      '')
    ];

    nix.registry = {
      # The image's own nixpkgs (nixosSystem registers it by default too;
      # a test VM doesn't).
      nixpkgs.to = {
        type = "path";
        path = "${pkgs.path}";
      };
      home-manager.flake = cfg.homeManager;
      macro-base.to = {
        type = "path";
        path = "${cfg.base}";
      };
    };

    nix.settings = {
      # Flake names resolve through the computer's own registry (above),
      # never a download of the global one on every evaluation; any flake
      # is still reachable by URL (`github:owner/repo`).
      flake-registry = "";
      # So the teammate never fills its disk: a build that would leave less
      # than 1 GiB free on the store's disk first collects garbage, up to
      # 4 GiB.
      min-free = 1024 * 1024 * 1024;
      max-free = 4 * 1024 * 1024 * 1024;
    };
  };
}
