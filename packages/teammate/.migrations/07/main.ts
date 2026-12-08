import { mkdir, stat, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/** The starter's `home/`: a Home Manager configuration on the computer image's nixpkgs. */
const seeded: readonly (readonly [string, string])[] = [
  ["home/.gitignore", "# Locked again on every switch to this computer image's own nixpkgs and\n# Home Manager (`home-manager` guide), so it never pins an image's.\nflake.lock\n"],
  ["home/flake.nix", "# Your computer's environment, yours to shape: the tools you install and how\n# they are set up, as a Home Manager configuration. Change home.nix (or add\n# modules beside it), commit, then switch to it:\n#\n#   home-manager switch --flake ~/workspace/home\n#\n# The `home-manager` guide has the rest. The inputs are your computer\n# image's own nixpkgs and Home Manager, and Macro's defaults (`macro-base`,\n# which you can override), so a switch downloads only packages, and after\n# an image update builds against the new image's.\n{\n  inputs = {\n    nixpkgs.url = \"flake:nixpkgs\";\n    home-manager = {\n      url = \"flake:home-manager\";\n      inputs.nixpkgs.follows = \"nixpkgs\";\n    };\n    macro-base = {\n      url = \"flake:macro-base\";\n      flake = false;\n    };\n  };\n\n  outputs =\n    {\n      nixpkgs,\n      home-manager,\n      macro-base,\n      ...\n    }:\n    {\n      homeConfigurations.macro = home-manager.lib.homeManagerConfiguration {\n        pkgs = nixpkgs.legacyPackages.x86_64-linux;\n        modules = [\n          \"${macro-base}\"\n          ./home.nix\n        ];\n      };\n    };\n}\n"],
  ["home/home.nix", "# Your tools and their settings. Add, try and change what you like: every\n# switch is a generation you can roll back to (the `home-manager` guide).\n{ pkgs, ... }:\n{\n  # Home Manager's state version: the release this file was first made\n  # with. Leave it as it is.\n  home.stateVersion = \"26.11\";\n\n  home.packages = [\n    # pkgs.ripgrep\n  ];\n}\n"],
];

const exists = (path: string): Promise<boolean> =>
  stat(path).then(
    () => true,
    () => false
  );

/** Seeds `home/` as the starter has it, unless the brain already has a `home`. */
export const apply = async (repo: string): Promise<boolean> => {
  if (await exists(join(repo, 'home'))) return false;
  await mkdir(join(repo, 'home'));
  for (const [path, text] of seeded)
    await writeFile(join(repo, path), text, { flag: 'wx' });
  return true;
};
