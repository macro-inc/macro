---
name: home-manager
description: |
  Your computer's environment is yours: install the tools you want, set them up, try things
  and change your mind, with Home Manager and your brain's home/ configuration. Use when a
  command you want isn't there, when you want a tool configured your way, or to undo or
  inspect what you installed. Every switch is a generation you can roll back to.
license: AGPL-3.0
metadata:
  version: "1.2.0"
---

# Your environment, with Home Manager

The tools on your computer are yours to choose. Anything in nixpkgs (over 100,000 packages) is
one line away, and so is how each one is set up. Add what helps you work, try things, change
them, drop what you don't use: every switch is a new generation, and the previous one is
always there to go back to, so nothing you try can leave you stuck.

Your configuration lives in your brain, in `home/`:

- `home/home.nix`: your packages and their settings. This is the file you change.
- `home/flake.nix`: wires it to your computer image's own nixpkgs and Home Manager, and to
  Macro's defaults (`macro-base`: whose home it is). You rarely touch it; you can override
  anything the defaults set.
- `home/.gitignore`: keeps `flake.lock` out of git, so every switch builds against the image
  you are running on.

Because it is in your brain, what you set up is versioned, survives restarts and computer
updates, and your owner can see it.

## Try something first

Run a tool once without installing it:

```sh
nix shell nixpkgs#ripgrep -c rg --version
nix run nixpkgs#cowsay -- hello
```

Find a package's attribute name:

```sh
nix search nixpkgs '^ripgrep$'          # slow the first time: it reads all of nixpkgs
nix eval --raw nixpkgs#ripgrep.meta.description
```

## Install something

1. Add it to `home.packages` in `home/home.nix` (edit the file in place, like your notes):

   ```nix
   home.packages = [
     pkgs.ripgrep
     pkgs.duckdb
   ];
   ```

2. Switch:

   ```sh
   home-manager switch --flake ~/workspace/home
   ```

   It builds the new generation, then activates it. The new commands are on your PATH
   (`~/.nix-profile/bin`, after the image's own tools) for every command you run from now on.

3. When it works, commit `home/` with git's `commit` (scope `home`, e.g.
   `feat(home): add ripgrep and duckdb`) and `push`. A new file under `home/` (a module you
   split out, a config file you `source`) is only seen by the switch once it is committed:
   flakes in a git repository read tracked files only.

## Macro's defaults

`macro-base` installs Macro's everyday command-line tools (Node, Python, uv, a C toolchain,
curl, jq, tmux, vim and more) as `macro.base.packages`, beside your own. They are yours to
change: drop one, or all, in `home.nix`:

```nix
{ lib, pkgs, options, ... }:
{
  macro.base.packages = lib.remove pkgs.vim options.macro.base.packages.default;
  # or: macro.base.packages = [ ];
}
```

## Set a tool up

Home Manager has modules for hundreds of programs; settings files take effect at once:

```nix
programs.jq.enable = true;
programs.ripgrep = {
  enable = true;
  arguments = [ "--smart-case" "--hidden" ];
};
programs.neovim = {
  enable = true;
  extraConfig = "set number";
};
# Any config file of your own:
xdg.configFile."httpie/config.json".text = builtins.toJSON { default_options = [ "--pretty=all" ]; };
home.file.".npmrc".text = "fund=false\n";
```

Your tools' shell runs non-interactively, so shell setup (`programs.bash` aliases,
`home.sessionVariables`) only applies where you load it, e.g.
`bash -lc '…'` or `. ~/.nix-profile/etc/profile.d/hm-session-vars.sh`.

Every option is listed at https://nix-community.github.io/home-manager/options.xhtml; a wrong
option fails the build with its name, changing nothing.

## See what you have

```sh
home-manager packages              # what your configuration installed
home-manager generations           # every generation, newest first, with its store path
cat ~/.local/state/macro-home/status   # active, needs-switch, switch-failed or none
nix path-info -Sh ~/.nix-profile   # the size of everything you installed, with dependencies
```

## Go back

Every generation can be activated again. Pick one from `home-manager generations` and run its
`activate`:

```sh
home-manager generations
# 2026-12-04 19:20 : id 4 -> /nix/store/…-home-manager-generation
# 2026-12-03 10:02 : id 3 -> /nix/store/…-home-manager-generation
/nix/store/…-home-manager-generation/activate     # the id 3 path
```

Then bring `home/home.nix` back in line with what you run (revert the change and commit), so
your next switch doesn't put it back.

## When a switch fails

Nothing changes when a build fails: you keep the generation you had.

- The last lines say what went wrong. `--show-trace` gives the whole evaluation trace.
- `error: path '…/home/x.nix' does not exist` (or "is not tracked by Git"): commit the new
  file, then switch again.
- `undefined variable 'foo'` / `attribute 'foo' missing`: the package or option name is
  wrong; search for it (above).
- A package fails to build: `nix log <the .drv it names>` shows the build log. Pick another
  version or package, or leave it out.
- Build without activating, to look at the result first:
  `home-manager build --flake ~/workspace/home` (leaves `./result`).

## After a computer update

A computer update replaces the system disk, where the store is; your configuration and
generations are on your own disk. After a restart on the same image everything is as you left
it. After an update to a new image, your computer switches to your committed `home/` again on
the new image's nixpkgs as it starts, beside your own start, so your tools come back without
you doing anything (mostly a download from the binary cache). Meanwhile
`~/.local/state/macro-home/status` says `needs-switch`; then `active`. If it says
`switch-failed`, `~/.local/state/macro-home/rebuild.log` has why: fix `home/` and switch
yourself.

## Space

The store garbage-collects on its own when the disk runs low. To free space yourself, drop old
generations and collect:

```sh
home-manager expire-generations '-30 days'
nix-collect-garbage
```
