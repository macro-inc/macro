# A teammate's own tools: Home Manager, native. The teammate keeps its
# configuration in its brain (`home/flake.nix`, `home/home.nix`, seeded by
# packages/starter-agent and brain migration 07) and runs
# `home-manager switch --flake ~/workspace/home` itself. Its flake's inputs
# are the flake registry's `nixpkgs`, `home-manager` and `macro-base`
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
  # `default.nix` and `tools.nix` beside what this image decides.
  base = pkgs.runCommand "macro-base" { } ''
    mkdir $out
    cp ${./_macro-base/default.nix} $out/default.nix
    cp ${./_macro-base/tools.nix} $out/tools.nix
    cp ${
      json.generate "macro-base-settings.json" {
        username = config.users.users.macro.name;
        homeDirectory = cfg.directory;
      }
    } $out/settings.json
  '';
  registry = json.generate "macro-flake-registry.json" {
    version = 2;
    flakes =
      lib.mapAttrsToList
        (id: path: {
          from = {
            type = "indirect";
            inherit id;
          };
          to = {
            type = "path";
            inherit path;
          };
        })
        {
          # The same nixpkgs as the image's (`home-manager` follows it).
          nixpkgs = cfg.homeManager.inputs.nixpkgs.outPath;
          home-manager = cfg.homeManager.outPath;
          macro-base = "${cfg.base}";
        };
  };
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
      description = "Macro's defaults, the flake `macro-base` in the registry.";
    };
    cli = lib.mkOption {
      type = lib.types.package;
      readOnly = true;
      # Home Manager reads USER, which an older teammate runtime's tools
      # don't pass on.
      default = pkgs.writeShellScriptBin "home-manager" ''
        export USER="''${USER:-$(id -un)}"
        exec ${cfg.homeManager.packages.${pkgs.stdenv.hostPlatform.system}.home-manager}/bin/home-manager "$@"
      '';
      description = "The `home-manager` command on the image.";
    };
    directory = lib.mkOption {
      type = lib.types.str;
      default = "${config.users.users.macro.home}/agent";
      description = "The home the configuration manages: the teammate's HOME.";
    };
  };

  config = lib.mkIf config.macro.box.agentMode {
    environment.systemPackages = [ cfg.cli ];

    nix.settings = {
      # The flake registry: the image's nixpkgs, Home Manager and
      # macro-base, which a brain's `home/flake.nix` names. Nix resolves a
      # flake's inputs through this one (the global registry), never the
      # system registry, and never downloads it; any other flake is still
      # reachable by URL (`github:owner/repo`).
      flake-registry = registry;
      # So the teammate never fills its disk: a build that would leave less
      # than 1 GiB free on the store's disk first collects garbage, up to
      # 4 GiB.
      min-free = 1024 * 1024 * 1024;
      max-free = 4 * 1024 * 1024 * 1024;
    };
  };
}
