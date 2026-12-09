# Macro's defaults for a teammate's Home Manager configuration, which its
# `home/flake.nix` imports first. Everything here is a default the teammate
# can override or drop. The image registers this directory as the flake
# `macro-base` (`_home.nix`), with `settings.json` written from its options.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  settings = lib.importJSON ./settings.json;
in
{
  options.macro.base.packages = lib.mkOption {
    type = lib.types.listOf lib.types.package;
    default = import ./tools.nix pkgs;
    defaultText = lib.literalExpression "import ./tools.nix pkgs";
    description = ''
      Macro's everyday command-line tools (`tools.nix`), installed with your
      own packages. Drop one with
      `macro.base.packages = lib.remove pkgs.vim options.macro.base.packages.default;`,
      or all with `macro.base.packages = [ ];`.
    '';
  };

  config = {
    home.username = lib.mkDefault settings.username;
    home.homeDirectory = lib.mkDefault settings.homeDirectory;
    home.packages = config.macro.base.packages;

    # The teammate's sandbox reaches no user manager to start services in.
    systemd.user.startServices = lib.mkDefault false;

    # One JSON line per activation in
    # ~/.local/state/macro-home/activations.jsonl, which the teammate's
    # runtime exports as `agent.home.switch` spans: the generation, the
    # packages it added and removed against the one before, how long the
    # activation took, and who ran it (MACRO_HOME_SOURCE: `rebuild` or
    # `boot` from the image's units, else a switch of the teammate's own).
    home.activation.macroStarted = lib.hm.dag.entryBefore [ "writeBoundary" ] ''
      macroStarted=$(${pkgs.coreutils}/bin/date +%s%3N)
    '';
    home.activation.macroRecord = lib.hm.dag.entryAfter [ "linkGeneration" ] ''
      if [[ ! -v DRY_RUN ]]; then
        macroNames() {
          [[ -n $1 && -e $1/home-path ]] || return 0
          # home-path is a link in the generation to the package set's own store path.
          ${pkgs.nix}/bin/nix-store --query --references "$(${pkgs.coreutils}/bin/readlink -f "$1/home-path")" \
            | ${pkgs.coreutils}/bin/cut -c45- | ${pkgs.coreutils}/bin/sort -u
        }
        macroState="''${XDG_STATE_HOME:-$HOME/.local/state}/macro-home"
        ${pkgs.coreutils}/bin/mkdir -p "$macroState"
        ${pkgs.jq}/bin/jq -cn \
          --arg source "''${MACRO_HOME_SOURCE:-switch}" \
          --arg generation "$(${pkgs.coreutils}/bin/basename "$(${pkgs.coreutils}/bin/readlink "$genProfilePath")")" \
          --argjson at "$(${pkgs.coreutils}/bin/date +%s%3N)" \
          --argjson started "$macroStarted" \
          --rawfile before <(macroNames "''${oldGenPath:-}") \
          --rawfile after <(macroNames "$newGenPath") \
          '($before | split("\n") | map(select(. != ""))) as $old
           | ($after | split("\n") | map(select(. != ""))) as $new
           | {kind: "activation", source: $source, generation: $generation, at: $at,
              activationMs: ($at - $started), packages: ($new | length),
              added: ($new - $old), removed: ($old - $new)}' \
          >> "$macroState/activations.jsonl"
      fi
    '';
  };
}
