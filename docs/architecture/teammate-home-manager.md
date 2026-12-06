# Teammate Home Manager

An agent teammate keeps its computer's environment (the tools it installs and how they are set
up) as a Home Manager configuration in its brain, `home/flake.nix` and `home/home.nix`. The
starter seeds them, and brain migration 07 adds them to older brains. It runs the native
`home-manager` CLI itself; the `home-manager` guide in `packages/teammate` teaches it.

## On the image (`nix/macro-box/_home.nix`)

- The `flake-registry` file names `nixpkgs` (the image's), `home-manager` (this repository's
  input, pinned to the nixpkgs lock's day; evaluation fails when the releases differ) and
  `macro-base` (`_macro-base/`: Macro's overridable defaults). Nix resolves a flake's inputs
  through that registry, never the system one. `flake.lock` is gitignored in the brain, so
  every switch locks to the running image.
- Generations and the profile live in the teammate's home on the data disk. The agent unit's
  PATH ends with `~/.nix-profile/bin`, so what it installs never shadows the image's tools.
- `_macro-base/tools.nix` is the one list of everyday command-line tools: the image installs
  it system-wide (people's computers use it), and `macro-base` installs it in the teammate's
  home as `macro.base.packages`, which the teammate can trim or clear.
- `min-free`/`max-free` collect garbage before a build fills the store's disk.

## Boot and image updates

An image update replaces the root disk, and the store with it.

- `macro-home-activate` (`files/home-activate`) runs before the agent. It activates the newest
  generation again when its files survived (a reboot); otherwise it builds nothing and writes
  `needs-switch` to `~/.local/state/macro-home/status`.
- `macro-home-rebuild` (`files/home-rebuild`) runs beside the agent's start, after the network.
  On `needs-switch` it runs `home-manager switch --flake ~/workspace/home#macro` against the new
  image under a lock, then writes `active`, or `switch-failed` with the output in
  `rebuild.log`.

## Telemetry

The native CLI reports nothing itself. `macro-base` appends a record of each activation (the
generation, the packages added and removed, the activation time, and who ran it: a switch, the
boot or the rebuild) to `~/.local/state/macro-home/activations.jsonl`, and `home-rebuild` one of
each rebuild with its outcome and total time. As each wake ends, the runtime exports the new
records as `agent.home.switch` and `agent.home.rebuild` spans under the wake's span
(`packages/teammate/behavior/agent/home-switches.ts`). A switch whose build fails is not
recorded, since activation never runs.

## Checks

`nix build .#checks.x86_64-linux.macro-box-home` runs a switch, rollback, reboot and image
update in the agent's sandbox (`nix/macro-box/_home-test.nix`).
