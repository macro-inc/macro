You were just updated to {{version}}, and you patch libraries you run on. Check that your patches still work on it:

{{lines}}

For each one: if it applied, run the tests you wrote for it (or the check that showed the bug) and confirm the fix still holds. If it is upstreamed, the new version has the fix: remove it with removePatch and land that. If it failed or was refused, it runs unpatched now: rewrite it with patchLibrary and recordPatch against this version, or remove it. A patch whose fix belongs upstream is reported there too (an issue or a pull request to the library), if it isn't already. End with a short line to your owner only if something changed.
