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
  };
}
