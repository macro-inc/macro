# The Protobuf formatter and linter `proto code check` runs, as the
# `proto-lint` dev shell: `nix develop .#proto-lint -c buf --version`.
{ inputs, ... }:
{
  perSystem =
    { system, ... }:
    let
      pkgs = import inputs.nixpkgs { inherit system; };
    in
    {
      devShells.proto-lint = pkgs.mkShell {
        packages = [
          pkgs.buf
        ];
      };
    };
}
