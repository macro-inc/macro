{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    flake-parts.url = "github:hercules-ci/flake-parts";
    import-tree.url = "github:vic/import-tree";

    fenix.url = "github:nix-community/fenix";
    fenix.inputs.nixpkgs.follows = "nixpkgs";
    disko.url = "github:nix-community/disko";
    disko.inputs.nixpkgs.follows = "nixpkgs";
    crane.url = "github:ipetkov/crane";
    # Agent teammates' own tools on their computers, on the image's nixpkgs:
    # a commit of the same day as the nixpkgs lock, moved with it (its
    # release must be nixpkgs'; see nix/macro-box/AGENTS.md).
    home-manager.url = "github:nix-community/home-manager/3139deb8cafbe73b39b24451255b2fdd3426077e";
    home-manager.inputs.nixpkgs.follows = "nixpkgs";
    # The Macro computer's herdr and its official agent skill; see
    # nix/macro-box/AGENTS.md.
    herdr = {
      url = "github:herdrdev/herdr/v0.9.5";
      flake = false;
    };
    crane-tauri.url = "github:JPHutchins/crane-tauri";
    tauri-cef = {
      url = "github:macro-inc/tauri/9284281840e2bb7ed5959403cf16ac3609b5095c";
      flake = false;
    };
  };

  outputs = inputs: inputs.flake-parts.lib.mkFlake { inherit inputs; } (inputs.import-tree ./nix);
}
