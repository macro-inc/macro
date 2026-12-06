---
number: 7
title: Add home/, my computer's environment as a Home Manager configuration
why: A teammate's computer now ships Home Manager, so the tools it installs and how they are set up live in its brain, survive reboots and image updates, and switch and roll back as generations; new brains start with home/ from the starter.
owner_message: >-
  I added home/ to my repository: my computer's environment as a Home
  Manager configuration. I can now install my own tools and set them up
  there, and they stay across restarts and computer updates. Nothing is
  installed yet.
touches:
  - home
ask_owner: false
reversible: true
---

Adds `home/` as the starter has it: `flake.nix` (a Home Manager
configuration on your computer image's own nixpkgs and Home Manager, with
Macro's defaults from `macro-base`), `home.nix` (your packages and their
settings, empty to begin with) and `.gitignore` (`flake.lock`, which every
switch locks again to the image you run on).

Nothing is installed or switched: run
`home-manager switch --flake ~/workspace/home` when you add something (the
`home-manager` guide). A brain that already has a `home` is left as it is.

To undo it, remove `home/` and commit.
