{
  lib,
  fetchCrate,
  git,
  rustPlatform,
}:

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "qualifier";
  version = "0.8.0";

  src = fetchCrate {
    inherit (finalAttrs) pname version;
    unpack = false;
    hash = "sha256-7+Mgf2pIBMGmsfIep/OTDp05oNY0QDjknihI5vs5vUM=";
  };
  cargoHash = "sha256-AP4qMCvCClsA818LpXen4oUDcqvZGQI7LTDY3txhBPU=";

  nativeCheckInputs = [ git ];
  # The test can hit BrokenPipe when the CLI rejects the flags before reading stdin.
  checkFlags = [ "--skip=test_record_stdin_rejects_file_flag" ];

  meta = {
    description = "Record code-quality annotations alongside source files";
    homepage = "https://qualifier.dev";
    license = with lib.licenses; [
      mit
      asl20
    ];
    mainProgram = "qualifier";
  };
})
