# Use the same sccache release as the setup-sccache action. Rust cache hits
# reuse dependency scans and WebDAV writes can skip directory creation.
{
  stdenvNoCC,
  fetchurl,
  lib,
}:
let
  version = "0.21.0";
  targets = {
    x86_64-linux = {
      triple = "x86_64-unknown-linux-musl";
      hash = "sha256-F443wLDUj4+V9ytuqeHywTJ76Tgi3JjeNtJchR3GXIA=";
    };
    aarch64-linux = {
      triple = "aarch64-unknown-linux-musl";
      hash = "sha256-NmWymqKKa/QOsTy8VZoFl4ItPPbIaAFd4drNg3ImaRg=";
    };
    x86_64-darwin = {
      triple = "x86_64-apple-darwin";
      hash = "sha256-YUcmLSBrwKs87/C65KvcvCLp4P+Zk66h8dViF7hBV94=";
    };
    aarch64-darwin = {
      triple = "aarch64-apple-darwin";
      hash = "sha256-ZNAXmGkGrb7GytuuRtPEPt6c6aMwxaefxPAKqoCr7LE=";
    };
  };
  target =
    targets.${stdenvNoCC.hostPlatform.system}
      or (throw "sccache: no release binary for ${stdenvNoCC.hostPlatform.system}");
in
stdenvNoCC.mkDerivation {
  pname = "sccache";
  inherit version;
  src = fetchurl {
    url = "https://github.com/mozilla/sccache/releases/download/v${version}/sccache-v${version}-${target.triple}.tar.gz";
    inherit (target) hash;
  };
  dontConfigure = true;
  dontBuild = true;
  dontFixup = true;
  installPhase = ''
    runHook preInstall
    install -Dm755 sccache "$out/bin/sccache"
    runHook postInstall
  '';
  meta = {
    description = "Shared compilation cache";
    homepage = "https://github.com/mozilla/sccache";
    license = lib.licenses.asl20;
    mainProgram = "sccache";
    platforms = builtins.attrNames targets;
  };
}
