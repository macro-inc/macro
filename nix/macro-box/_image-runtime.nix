# The agent runtime an image carries: the published teammate runtime that
# image-runtime.json pins, never this tree's packages/teammate, so a change
# to the teammate's TypeScript doesn't change the image. Newer runtimes
# reach agents through the release rollout.
#
# It is that release's own `.#macro-agent-runtime`, evaluated from this
# (public) repository at its source commit, so it is the derivation the
# release was built from. That needs no credentials, unlike the private
# bundle bucket; the first evaluation on a machine downloads the commit's
# source once.
{ pkgs }:
let
  inherit (pkgs) lib;
  pin = lib.importJSON ./image-runtime.json;
  source = builtins.getFlake "github:macro-inc/macro/${pin.sourceSha}";
  runtime = source.packages.${pkgs.stdenv.hostPlatform.system}.macro-agent-runtime;
  # A release's major.minor is its commit's packages/teammate version.
  teammateVersion = (lib.importJSON "${source}/packages/teammate/package.json").version;
in
assert lib.assertMsg (
  builtins.match "[0-9a-f]{40}" pin.sourceSha != null
) "image-runtime.json: sourceSha must be a full commit SHA";
assert lib.assertMsg
  (
    pin.version == null
    || lib.versions.majorMinor pin.version == lib.versions.majorMinor teammateVersion
  )
  "image-runtime.json: release ${pin.version} is not ${pin.sourceSha}'s teammate ${teammateVersion}";
assert lib.assertMsg (runtime.drvPath == pin.drvPath)
  "image-runtime.json: ${pin.sourceSha}'s .#macro-agent-runtime is ${runtime.drvPath}, not the released ${pin.drvPath}";
runtime
