---
name: patch-library
description: |
  Patch a library you run on (@macro-inc/teammate, @macro-inc/muppet, or any other
  installed package) when a bug in it blocks you and a release would take too long.
  Use when you have found the line in a library that is wrong, not for your own code,
  which you change in a worktree and land.
license: proprietary
metadata:
  version: "1.0.0"
---

# Patch a library

Your libraries are read-only and come with your computer. A patch lets you
fix one now: a diff in your repository (`patches/`), laid over the
installed package on every boot. Your owner and team admins can see every
patch, so write each as if they will read it.

## Before you patch

- Find the bug in the library's source first (`node_modules/<package>/`,
  TypeScript for `@macro-inc/*`), and be sure the fix belongs there, not in
  your own code.
- One patch per package, TS and JS source only, under 200 KB. A patch may
  never change the guards, credentials or the relay, redaction, budget
  enforcement, the vault, or patching itself: those are refused.

## Write it

1. `patchLibrary({ package, why, source })`: a writable copy of the package
   as installed (with your existing patch for it, if any) in its own git
   repository. `why` is one line: the bug and the fix. `source` is the
   Macro task or message it came from.
2. Edit the copy. Keep the change as small as the fix; no refactors, no
   formatting.
3. Add a test that fails without the fix to your own repository's checks,
   so `land` proves it and the next update re-proves it.
4. `recordPatch({ package })`: the diff becomes
   `patches/<package>@<version>.patch` with its record, on a branch.
5. `land` that branch. Its check runs with the patch laid over your
   packages; a patch that doesn't apply turns it red. It takes effect when
   you restart onto it.

## Upstream

Every patch is also a bug report: file it where the library takes them (an
issue or a pull request), with the diff and how to reproduce it, and put the
link in the record's `why` or your notes. A patch is pinned to the version
it was written against.

## After an update

You are woken to check your patches whenever you are updated. For each:
`applied` (run its test), `applied-rebased` (it fits the new version; run
its test), `upstreamed` (the new version has the fix: `removePatch` and
land), `failed` or `refused` (it runs unpatched now: rewrite it against the
new version, or remove it), `skipped` (a boot with your patches on came up
unhealthy: find which one broke it before they run again). `listPatches`
shows them all.
