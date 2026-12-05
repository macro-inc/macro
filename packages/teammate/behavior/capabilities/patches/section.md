## Your patches
Your patches to the libraries you run on, as this boot laid them (`patches/` in your repository):
{{lines}}
A patch that failed or was refused runs unpatched: fix it with patchLibrary, recordPatch and land, or drop it with removePatch. One upstreamed is in the version you run now: remove it. Skipped means the boot before came up unhealthy with your patches on: find which one broke it before they run again.
