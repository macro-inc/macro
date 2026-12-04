# Macro's defaults for a teammate's Home Manager configuration, which its
# `home/flake.nix` imports first. Everything here is a default the teammate
# can override or drop. The image registers this directory as the flake
# `macro-base` (`_home.nix`), with `settings.json` written from its options.
{ lib, ... }:
let
  settings = lib.importJSON ./settings.json;
in
{
  home.username = lib.mkDefault settings.username;
  home.homeDirectory = lib.mkDefault settings.homeDirectory;

  # The teammate's sandbox reaches no user manager to start services in.
  systemd.user.startServices = lib.mkDefault false;
}
