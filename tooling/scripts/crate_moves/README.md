# crate_moves

Scripts behind the crate reorganization, which groups `crates/` one level
deep by feature (`crates/<group>/<crate>`). They are kept in the repo so
branches opened before a move can fix their paths afterwards.

| Script | Does |
| --- | --- |
| `move_crates.py maps/<n>.txt` | `git mv`s each `old new` pair and rewrites supported resource paths pointing at the old location: root `members` and `[workspace.dependencies]`, relative paths in manifests, `include_str!`, sqlx `migrations =`, CI, nix, `just` and docs. Recorded test data (fixtures, snapshots) is not touched. |
| `move_crates.py --rewrite-only maps/<n>.txt` | Only the rewrite, for a branch that merged a move and still has old paths. |
| `rename_packages.py old=new …` | Renames packages: dependency keys, `-p` flags, hakari lists, docs; preserves recorded data, migrations and tool provenance. |
| `rename_crate.py [--words] old new` | Renames a crate: directory, package, lib name, every `use`, manifest key, feature, `-p` flag and package list. `--words` also renames whole-word mentions in docs and comments for distinctive names. |
| `validate_paths.py` | Reports paths into `crates/` that no longer resolve: `include_str!`, sqlx `migrations =`/fixtures, `CARGO_MANIFEST_DIR` joins, justfile paths and root-relative `crates/...` strings. |
| `dedupe_layers.py` | Drops explicit crate paths from `.config/layers.toml` once a group glob covers them. |
| `group_agents.py <group> <layer> "<desc>"` | Writes `crates/<group>/AGENTS.md` listing the group's crates, nested split crates included. |
| `split_hex_crate.py crates/<group>/<name>` | Splits a hexagonal crate into `<name>_core`, `<name>_inbound` and `<name>_outbound` in `core/`, `inbound/` and `outbound/` under the crate, which stays as a facade; then applies `hex_splits/<name>.patch`. See below. |


`maps/` holds one map per move PR, in merge order.

## Path rewrite boundaries


Rust rewrites require a resource use context: `include!`, `include_str!`,
`include_bytes!` (also qualified with `std::`), `insta::glob!`'s directory,
`#[path = "..."]`, and SQLx test fixtures, migrations and `sqlx::migrate!`.
Fixtures and includes resolve against the source file; migrations resolve
against its Cargo manifest. Manifest paths also support
`concat!(env!("CARGO_MANIFEST_DIR"), "/../...")`, direct `Path`/`PathBuf`
manifest joins, and immutable manifest bindings in the same lexical block.
The scan follows simple immutable aliases; it does not infer provenance
through scopes, mutable bindings, dynamic expressions or escaped strings.
Inspect those resource uses and repair them explicitly when moving them.

A string's appearance never establishes a Rust resource use. Validation
inputs such as `".."` and `"../task"`, raw/byte strings, comments and unrelated
call arguments retain their contents. Markdown rewrites only link and
reference destinations outside code. Inline/fenced examples and command
arguments retain their contents because their runtime directory can differ
from the document's directory. Update moved file references in prose and
commands with their actual base in mind; prefer Markdown links for document
references that should move automatically. Shell heredoc bodies also retain
their exact contents; structural paths outside those bodies still rewrite.
Files with no potential parent-relative, manifest-leading-slash, justfile or
mapped root path match need no resource interpretation and remain unchanged.
When a potential rewrite is present, a heredoc inside a quoted command
substitution is rejected before any source rewrite or move; inspect and handle that resource explicitly rather than
letting the lexical scan guess at nested executable syntax.
Other structural config, manifest,
CI, Nix and justfile path rewriting keeps its existing behavior.

Both the mover and package renamer preserve recorded fixture/snapshot/testdata/
golden inputs, `.snap`, `.sse`, `.jsonl`, `.har`, and applied migrations byte
for byte. The crate-move tool implementation, maps and regression sources are
also excluded so executing a rename cannot rewrite its own historical inputs.
Ordinary package source/tests remain eligible for structural package renames.
Existing generated commits are not repaired by installing a corrected
script: regenerate their owning step and verify exact original blobs. A saved
split fixup must be regenerated against the corrected mechanical baseline when
it contains restorations of earlier incorrect rewrites. Preserve the reviewed
final source and old proof before regenerating; never discard unrelated fixups.

Run independent regressions: `python3 -B -m unittest discover -s
tooling/scripts/crate_moves -p test_move_crates.py`.

## Updating an open branch after a move lands

```sh
git merge origin/main                 # accept git's suggested location for files added in moved crates
git add -A
python3 tooling/scripts/crate_moves/move_crates.py --rewrite-only tooling/scripts/crate_moves/maps/<n>.txt
cargo x deps
```

Run every map that landed since your branch's merge base, in order.

`maps/22-renames.txt` lists the crate renames: the old and new directory,
whose last components are the old and new package names. `--rewrite-only`
fixes paths; dependency keys and `use` paths need the package rename too.
Dependency keys and Rust paths need the package rename too. Before changing a
short name, inspect its binding at each use site: nested grouped imports,
module aliases, glob imports and function turbofish can bind that same name
locally. Change only proven crate roots; preserve local and external members.
Run the relevant package check after each bounded translation.

Short names (`agent`, `model`, `chat`, `prompt`, `cal`, `initiative`,
`projects`) also match local modules; classify their bindings before rewriting.

## Splitting a hexagonal crate

A crate with `src/domain` splits into one crate per layer, nested in its
folder. `src/inbound`, `src/outbound` and modules placed with `[place]`
become the adapter crates; a crate with none of them gets only `core/`, and
the missing sides are recorded as `no_inbound`/`no_outbound`:

```
crates/<group>/<name>/            facade: `pub use <name>_core as domain;`, gated
                                  `inbound`/`outbound` re-exports, every feature
crates/<group>/<name>/core/       <name>_core: models, ports, services; no I/O
crates/<group>/<name>/inbound/    <name>_inbound
crates/<group>/<name>/outbound/   <name>_outbound
```

Callers keep their dependency, features and `<name>::domain::...` paths. The
`core` layer in `.config/layers.toml` keeps I/O out of every `*/core` crate
(`cargo x deps` fails on it).

The split is two checked-in steps, so the refresh pipeline replays it on a
new base: the script's deterministic output, then the crate's fixup patch.

```sh
python3 tooling/scripts/crate_moves/split_hex_crate.py --no-fixup crates/<group>/<name>
git add -A                                      # stage the script's output
# fix what the report lists and what cargo check finds, without staging
python3 tooling/scripts/crate_moves/split_hex_crate.py --save-fixup crates/<group>/<name>
cargo x deps && git add -A && git commit        # one commit per crate
```

The script writes the layer crates' final manifests and root entries, so the
patch (the unstaged diff, minus Cargo.lock, the root manifest and the other
`cargo x deps` outputs) applies to its output directly. Saving a fixup also
captures new untracked files inside the family without changing the index;
unrelated untracked files are excluded.

To replay (the refresh pipeline): `split_hex_crate.py crates/<group>/<name>`
(which applies `hex_splits/<name>.patch`), `cargo x deps`, commit. Settings
the scan cannot infer (where a module or data directory goes, a dependency
only a macro names) go in `hex_splits/<name>.toml`; see the script's
docstring. Prefer them to patch hunks in generated manifests, which break
when the crate's dependencies change.

For an existing hex crate whose transport module has a nonstandard name,
explicitly place the module in an adapter:

```toml
[place]
api = "inbound"
```

This creates `inbound/` even without an original `src/inbound` module, moves
`api` there, and preserves its original facade alias and bin entry points.
Only explicit top-level module placements create missing inbound/outbound
parts; ordinary splits keep their existing part set. Each module retains
its own `cfg` attributes and feature forwarding. The new adapter is present
with defaults disabled on family edges; module gates are not promoted into
an invented adapter-wide gate. Run facade and standalone adapter checks with
and without defaults. Placement does not resolve existing handler/adapter
coupling or authorize looser architecture rules; review those boundaries
and capture required visibility corrections in the family fixup.

Prove replay in a separate temporary worktree at the split commit's parent,
using the final script and the same settings and patch. Compare its result
with the split commit. Preserve the task worktree and index; never reset or
clean that worktree to test replay. Entries in a no-split proposal require
review before they reduce the scoped inventory.

Saved complete fixup patches retain empty context lines, including at hunk
ends. The narrow `.gitattributes` rule for `hex_splits/*.patch` preserves
those lines without relaxing whitespace checks on source files.

Run splitter regressions with `python3 -B -m unittest discover -s
tooling/scripts/crate_moves -p 'test_*.py'`.

Use `split_hex_crate.py --normalize crates/<group>/<name>` for an existing
partial family whose adapter crates are still named `<name>_inbound` or
`<name>_outbound` in sibling directories. It splits the domain into `core/`,
nests the existing adapters, points their imports and dependencies at the
core, and adds optional facade re-exports. Existing direct adapter callers
retain their default features. Save and replay fixups with the same workflow.
The parser keeps ordinary crate-header explanations immediately before inner
`#![...]` attributes with those attributes, including intervening blank lines.
For these newly recognized explanatory headers, every generated library keeps
the comments and complete attributes in order before its generated crate docs;
`//!` docs retain their existing relocation. Ordinary item comments and outer
docs/attributes stay attached to their items. No family preprocessing is needed.

The implementation separates source/path moves, Cargo feature generation
(`hex_split_manifest.py`), and partial-family normalization (`hex_normalize.py`).

For the refresh pipeline, `replay_hex_split.py <original-split-commit>`
regenerates one split from the current source. Run it in the refreshed
worktree after the move maps and final splitter tooling, inside the allocated build slot
with the selected trusted Rust toolchain. It infers the family and normalization mode from the
original commit, copies that commit's fixup/settings, runs the corrected
splitter and `cargo x deps`, and stops for inspection. Commit the result
with `git commit -C <original-split-commit>`. Replay split commits in their
original order; patches can also update callers in other families. It
requires a clean worktree and refuses an already split family.
