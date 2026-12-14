# kache, the Rust compiler cache local dev shells use (not in nixpkgs). The
# release binaries are static on Linux, so they run as shipped.
{
  stdenvNoCC,
  fetchurl,
  lib,
}:
let
  release = builtins.fromJSON (builtins.readFile ./kache-release.json);
  inherit (release) version;
  targets = lib.filterAttrs (name: _: !(lib.hasSuffix "-windows" name)) release.targets;
  target =
    targets.${stdenvNoCC.hostPlatform.system}
      or (throw "kache: no release binary for ${stdenvNoCC.hostPlatform.system}");
in
stdenvNoCC.mkDerivation {
  pname = "kache";
  inherit version;
  src = fetchurl {
    url = "https://github.com/kunobi-ninja/kache/releases/download/v${version}/kache-${target.triple}.tar.gz";
    inherit (target) hash;
  };
  sourceRoot = ".";
  dontConfigure = true;
  dontBuild = true;
  dontFixup = true;
  installPhase = ''
    runHook preInstall
    # kache runs kache-engine from its own directory.
    install -Dm755 kache kache-engine -t "$out/bin"
    runHook postInstall
  '';
  meta = {
    description = "Compiler cache for Rust";
    homepage = "https://github.com/kunobi-ninja/kache";
    license = lib.licenses.asl20;
    mainProgram = "kache";
    platforms = builtins.attrNames targets;
  };
}
