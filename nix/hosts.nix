# NixOS hosts. Host modules live under hosts/_nixos (the underscore keeps
# import-tree from loading them as flake-parts modules).
{ inputs, self, ... }:
{
  flake.nixosConfigurations.firecracker-prod-1 = inputs.nixpkgs.lib.nixosSystem {
    modules = [
      inputs.disko.nixosModules.disko
      ./hosts/_nixos/firecracker-prod-1.nix
      { macro.firecrackerHost.package = self.packages.x86_64-linux.firecracker-host; }
    ];
  };

  perSystem =
    {
      pkgs,
      lib,
      self',
      ...
    }:
    {
      checks = lib.optionalAttrs (pkgs.stdenv.hostPlatform.system == "x86_64-linux") {
        firecracker-host = import ./hosts/_nixos/firecracker-host-test.nix {
          inherit pkgs;
          package = self'.packages.firecracker-host;
          guestAgent = self'.packages.firecracker-guest-agent;
        };
      };
    };
}
