# Your computer's environment, yours to shape: the tools you install and how
# they are set up, as a Home Manager configuration. Change home.nix (or add
# modules beside it), commit, then switch to it:
#
#   home-manager switch --flake ~/workspace/home
#
# The `home-manager` guide has the rest. The inputs are your computer
# image's own nixpkgs and Home Manager, and Macro's defaults (`macro-base`,
# which you can override), so a switch downloads only packages, and after
# an image update builds against the new image's.
{
  inputs = {
    nixpkgs.url = "flake:nixpkgs";
    home-manager = {
      url = "flake:home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    macro-base = {
      url = "flake:macro-base";
      flake = false;
    };
  };

  outputs =
    {
      nixpkgs,
      home-manager,
      macro-base,
      ...
    }:
    {
      homeConfigurations.macro = home-manager.lib.homeManagerConfiguration {
        pkgs = nixpkgs.legacyPackages.x86_64-linux;
        modules = [
          "${macro-base}"
          ./home.nix
        ];
      };
    };
}
