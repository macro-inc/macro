# The Bun the agent teammate runs on. nixpkgs' Bun 1.3.13 times out in
# Playwright's connectOverCDP, which the agent's browser capability and its
# checks use; 1.4.2 connects. The runtime's transpiler cache is built with
# this same Bun, since Bun ignores another version's cache. Drop this once
# nixpkgs ships >= 1.4.2.
{ pkgs }:
assert pkgs.lib.assertMsg (pkgs.lib.versionOlder pkgs.bun.version "1.4.2")
  "nixpkgs ships Bun ${pkgs.bun.version}; drop the agent's Bun override";
pkgs.bun.overrideAttrs {
  version = "1.4.2";
  src = pkgs.fetchurl {
    url = "https://github.com/oven-sh/bun/releases/download/bun-v1.4.2/bun-linux-x64.zip";
    hash = "sha256-NjaPrvdSeHXV/6UuU81IAhdB8qg+tiCKjdZAaNQiqRM=";
  };
}
