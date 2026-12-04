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
#
# The pin is always a release, and ships `identity`, `<sourceSha>:<digest>`
# as the guest updater names a bundle: asked for that release, a computer
# still on its image already runs it, so the rollout records it without a
# download. The release's own files are linked beside it, so the checked
# derivation stays the released one. To boot an unreleased runtime, set
# `macro.box.agent.runtime` instead.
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
assert lib.assertMsg (builtins.isString pin.version)
  "image-runtime.json: version must be the pinned release's";
assert lib.assertMsg
  (lib.versions.majorMinor pin.version == lib.versions.majorMinor teammateVersion)
  "image-runtime.json: release ${pin.version} is not ${pin.sourceSha}'s teammate ${teammateVersion}";
assert lib.assertMsg (runtime.drvPath == pin.drvPath)
  "image-runtime.json: ${pin.sourceSha}'s .#macro-agent-runtime is ${runtime.drvPath}, not the released ${pin.drvPath}";
assert lib.assertMsg (
  builtins.match "[0-9a-f]{64}" pin.digest != null
) "image-runtime.json: digest must be the bundle's SHA-256";
pkgs.runCommand "macro-agent-runtime-${pin.version}" { } ''
  mkdir $out
  for entry in ${runtime}/*; do
    ln -s "$entry" $out/
  done
  printf '%s\n' ${lib.escapeShellArg "${pin.sourceSha}:${pin.digest}"} >$out/identity
''
