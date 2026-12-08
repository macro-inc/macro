# A cargo workspace cut down to some members' dependency closure, computed
# at evaluation time from the repository's manifests and Cargo.lock.
#
# The full workspace's Cargo.lock and root Cargo.toml change whenever any crate
# bumps any dependency, and the hakari crate (workspace-hack) unifies the
# features of every third-party crate in the repository. A buildDepsOnly over
# the full workspace therefore rebuilds on almost every main commit. This
# workspace has instead:
#
# - only the given member dirs, with their dev-dependencies removed (a
#   `cargo build --bin` never compiles them, and they may name crates outside
#   the closure);
# - the hakari crate (workspace-hack) cut down to the third-party packages the
#   members already depend on, so each of those keeps the features the full
#   workspace unifies (the binaries match a full-workspace build) without
#   compiling packages the members never use (it has no build script, so its
#   build-dependencies only feed cargo's feature resolution, which keeps the
#   features of every unit both builds compile identical);
# - a root manifest with only the workspace dependencies, [patch] entries and
#   release profile the members use;
# - a Cargo.lock with only the packages reachable from the members' normal and
#   build dependencies.
#
# Every file is written from values read at evaluation time, so a derivation
# built from it only changes when one of those values changes. The lock is
# pruned, not resolved by cargo, so builds must not pass `--locked`; vendoring
# from the pruned lock keeps them offline and on the same versions.
{
  pkgs,
  craneLib,
}:
{
  # Name of the sources; the dummy and the real source share it.
  name,
  # The repository root, holding Cargo.toml and Cargo.lock.
  root,
  # Workspace member dirs relative to root; may include hakariDir and
  # hexagonal family roots (dirs without a Cargo.toml, see familyRootSrc).
  memberDirs,
  # Real sources of one member dir.
  crateDirSrc,
  # A family root's own files (without its layer crates), which its layer
  # crates embed; merged into the real source.
  familyRootSrc,
  # Workspace-root files the members read at build time (.sqlx, assets).
  rootDepsSrc,
  outputHashes,
  hakariDir ? "crates/workspace_hack",
}:
let
  inherit (pkgs) lib;
  inherit (builtins)
    attrNames
    attrValues
    concatMap
    elem
    elemAt
    filter
    fromTOML
    head
    isAttrs
    length
    listToAttrs
    readFile
    ;

  rootManifest = fromTOML (readFile (root + "/Cargo.toml"));
  workspaceDependencies = rootManifest.workspace.dependencies or { };
  hakariManifest = fromTOML (readFile (root + "/${hakariDir}/Cargo.toml"));
  hakariName = hakariManifest.package.name;

  listedDirs = lib.sort lib.lessThan (lib.unique (filter (dir: dir != hakariDir) memberDirs));
  isCrateDir = dir: builtins.pathExists (root + "/${dir}/Cargo.toml");
  dirs = filter isCrateDir listedDirs;
  familyRoots = filter (dir: !(isCrateDir dir)) listedDirs;

  withoutDevDependencies =
    manifest:
    removeAttrs manifest [ "dev-dependencies" ]
    // lib.optionalAttrs (manifest ? target) {
      target = lib.mapAttrs (_: table: removeAttrs table [ "dev-dependencies" ]) manifest.target;
    };

  manifests = lib.genAttrs dirs (
    dir: withoutDevDependencies (fromTOML (readFile (root + "/${dir}/Cargo.toml")))
  );

  # { key, spec } for each normal and build dependency, every target.
  dependencyEntries =
    manifest:
    concatMap (table: lib.mapAttrsToList (key: spec: { inherit key spec; }) table) (
      [
        (manifest.dependencies or { })
        (manifest.build-dependencies or { })
      ]
      ++ concatMap (table: [
        (table.dependencies or { })
        (table.build-dependencies or { })
      ]) (attrValues (manifest.target or { }))
    );

  isWorkspaceEntry = entry: isAttrs entry.spec && (entry.spec.workspace or false);

  packageNameOf =
    entry:
    let
      spec = if isWorkspaceEntry entry then workspaceDependencies.${entry.key} else entry.spec;
    in
    if isAttrs spec then spec.package or entry.key else entry.key;

  usedWorkspaceKeys = lib.unique (
    concatMap (
      manifest: map (entry: entry.key) (filter isWorkspaceEntry (dependencyEntries manifest))
    ) (attrValues manifests)
  );

  # Package name → the names of its normal and build dependencies.
  memberDependencyNames = listToAttrs (
    map (manifest: {
      name = manifest.package.name;
      value = map packageNameOf (dependencyEntries manifest);
    }) (attrValues manifests)
  );

  patches = rootManifest.patch.crates-io or { };
  pathPatchNames = lib.mapAttrsToList (key: spec: spec.package or key) (
    lib.filterAttrs (_: spec: spec ? path) patches
  );

  # ── Cargo.lock ──────────────────────────────────────────────
  lock = fromTOML (readFile (root + "/Cargo.lock"));
  isLocal = package: !(package ? source);
  isMember = package: isLocal package && memberDependencyNames ? ${package.name};
  isHakari = package: isLocal package && package.name == hakariName;
  packageKey = package: "${package.name} ${package.version} ${package.source or ""}";
  packagesByName = lib.groupBy (package: package.name) lock.package;

  # A lock dependency is "name", "name version" or "name version (source)".
  resolve =
    dependency:
    let
      parts = lib.splitString " " dependency;
      candidates = packagesByName.${head parts};
      matches =
        package:
        (length parts < 2 || package.version == elemAt parts 1)
        && (length parts < 3 || "(${package.source or ""})" == elemAt parts 2);
      found = filter matches candidates;
    in
    if length found == 1 then
      head found
    else
      throw "pruned-cargo-workspace: cannot resolve lock dependency '${dependency}'";

  # Local packages that may appear: members, the hakari crate and [patch]
  # crates under vendor/. A dependency on anything else local is a member
  # missing from memberDirs.
  allowedLocal = package: isMember package || isHakari package || elem package.name pathPatchNames;

  dependenciesOf =
    package:
    let
      resolved = map resolve (package.dependencies or [ ]);
    in
    if isHakari package then
      [ ]
    else if isMember package then
      filter (dependency: elem dependency.name memberDependencyNames.${package.name}) resolved
    else
      resolved;

  checked =
    package:
    if isLocal package && !(allowedLocal package) then
      throw "pruned-cargo-workspace: ${name} depends on workspace crate '${package.name}', missing from memberDirs"
    else
      package;

  reachable = map (item: item.package) (
    builtins.genericClosure {
      startSet = map (package: {
        key = packageKey package;
        inherit package;
      }) (filter isMember lock.package);
      operator =
        item:
        map (dependency: {
          key = packageKey dependency;
          package = checked dependency;
        }) (dependenciesOf item.package);
    }
  );

  reachableKeys = lib.genAttrs (map packageKey reachable) (_: true);

  # The hakari crate's edges do not widen the closure, but its pruned manifest
  # still names the reachable packages it unifies.
  lockDependenciesOf =
    package:
    if isHakari package then
      filter (dependency: reachableKeys ? ${packageKey dependency}) (
        map resolve (package.dependencies or [ ])
      )
    else
      dependenciesOf package;

  dependencyString =
    dependency:
    if length packagesByName.${dependency.name} == 1 then
      dependency.name
    else
      "${dependency.name} ${dependency.version}"
      + lib.optionalString (dependency ? source) " (${dependency.source})";

  prunedLock = {
    inherit (lock) version;
    package = lib.sortOn packageKey (
      map (
        package:
        let
          dependencies = map dependencyString (lockDependenciesOf package);
        in
        removeAttrs package [ "dependencies" ]
        // lib.optionalAttrs (dependencies != [ ]) { inherit dependencies; }
      ) reachable
    );
  };

  # ── Root manifest ───────────────────────────────────────────
  lockedSources = lib.unique (
    concatMap (package: lib.optional (package ? source) package.source) reachable
  );
  localNames = map (package: package.name) (filter isLocal reachable);
  usedPatches = lib.filterAttrs (
    key: spec:
    if spec ? path then
      elem (spec.package or key) localNames
    else if spec ? git then
      builtins.any (source: lib.hasPrefix "git+${spec.git}" source) lockedSources
    else
      throw "pruned-cargo-workspace: unsupported [patch.crates-io] entry '${key}'"
  ) patches;
  usedPatchDirs = map (spec: spec.path) (filter (spec: spec ? path) (attrValues usedPatches));

  rootManifestFile = craneLib.writeTOML "Cargo.toml" (
    {
      # Keep [workspace.package], [workspace.lints] and the like: members may
      # inherit them.
      workspace = removeAttrs rootManifest.workspace [ "default-members" ] // {
        members = dirs ++ [ hakariDir ];
        exclude = [ "vendor" ];
        dependencies = lib.filterAttrs (key: _: elem key usedWorkspaceKeys) workspaceDependencies;
      };
    }
    // lib.optionalAttrs (usedPatches != { }) { patch.crates-io = usedPatches; }
    // lib.optionalAttrs (rootManifest.profile.release or null != null) {
      profile.release = rootManifest.profile.release;
    }
  );

  lockFile = craneLib.writeTOML "Cargo.lock" prunedLock;

  # Whether a locked version satisfies a hakari requirement ("1", "0.13",
  # "=1.2.3", "2.0.0-rc.25"): the release components up to the first nonzero
  # one must be equal, all of them for "=". This is wider than cargo's rule
  # for prereleases, never narrower, so no entry cargo would match is dropped;
  # an entry it keeps that cargo would not match fails the offline build.
  satisfies =
    requirement: version:
    let
      bare = lib.removePrefix "=" (lib.removePrefix "^" requirement);
      release = text: head (lib.splitString "-" (head (lib.splitString "+" text)));
      wanted = lib.splitString "." (release bare);
      locked = lib.splitString "." (release version);
      firstNonzero = lib.lists.findFirstIndex (part: part != "0") null wanted;
      significant =
        if lib.hasPrefix "=" requirement || firstNonzero == null then length wanted else firstNonzero + 1;
    in
    if builtins.match "[=^]?[0-9]+(\\.[0-9]+)*(-[0-9A-Za-z.]+)?" requirement == null then
      throw "pruned-cargo-workspace: unsupported hakari requirement '${requirement}'"
    else
      lib.take significant wanted == lib.take significant locked;

  # Third-party packages hakari may name: registry and git ones, and the
  # [patch] crates under vendor/, which the lock records without a source.
  reachableThirdParty = filter (package: !(isMember package) && !(isHakari package)) reachable;

  # Whether hakari entry `key = spec` names `package`: by git source, by path
  # (a [patch] crate under vendor/), or by version requirement.
  hakariEntryMatches =
    key: spec: package:
    let
      packageName = if isAttrs spec then spec.package or key else key;
    in
    packageName == package.name
    && (
      if isAttrs spec && spec ? git then
        lib.hasPrefix "git+${spec.git}" (package.source or "")
      else if isAttrs spec && spec ? path then
        isLocal package
      else
        satisfies (if isAttrs spec then spec.version else spec) package.version
    );

  hakariKeeps = key: spec: builtins.any (hakariEntryMatches key spec) reachableThirdParty;

  pruneHakariTable = lib.filterAttrs hakariKeeps;
  pruneHakariTables =
    table:
    lib.mapAttrs (
      section: value:
      if section == "dependencies" || section == "build-dependencies" then
        pruneHakariTable value
      else
        value
    ) table;

  prunedHakariManifest =
    pruneHakariTables hakariManifest
    // lib.optionalAttrs (hakariManifest ? target) {
      target = lib.mapAttrs (_: pruneHakariTables) hakariManifest.target;
    };

  # Every reachable package the full lock's hakari crate unifies must keep an
  # entry, or its features would silently differ from a full-workspace build.
  hakariEntries =
    manifest:
    concatMap
      (section: lib.mapAttrsToList (key: spec: { inherit key spec; }) (manifest.${section} or { }))
      [
        "dependencies"
        "build-dependencies"
      ];
  keptHakariEntries =
    hakariEntries prunedHakariManifest
    ++ concatMap hakariEntries (attrValues (prunedHakariManifest.target or { }));
  keepsEntryFor =
    package: builtins.any (entry: hakariEntryMatches entry.key entry.spec package) keptHakariEntries;
  unifiedReachable = concatMap (
    package:
    filter (dependency: reachableKeys ? ${packageKey dependency}) (
      map resolve (package.dependencies or [ ])
    )
  ) (filter isHakari lock.package);
  unkeptUnified = filter (package: !(keepsEntryFor package)) unifiedReachable;
  # And every kept entry must name only packages the full lock's hakari crate
  # links: with two semver-compatible versions of one package, an entry kept for
  # the one hakari links could land its features on the other offline.
  unifiedKeys = lib.genAttrs (map packageKey unifiedReachable) (_: true);
  strayMatches = concatMap (
    entry:
    filter (
      package: hakariEntryMatches entry.key entry.spec package && !(unifiedKeys ? ${packageKey package})
    ) reachableThirdParty
  ) keptHakariEntries;

  hakariManifestFile =
    if strayMatches != [ ] then
      throw "pruned-cargo-workspace: workspace-hack entries match ${
        lib.concatMapStringsSep ", " packageKey strayMatches
      }, which the full workspace-hack does not unify"
    else if unkeptUnified != [ ] then
      throw "pruned-cargo-workspace: workspace-hack unifies ${
        lib.concatMapStringsSep ", " packageKey unkeptUnified
      } but the pruned workspace-hack keeps no entry for it"
    else
      craneLib.writeTOML "Cargo.toml" prunedHakariManifest;

  memberManifestFiles = lib.mapAttrs (
    dir: manifest: craneLib.writeTOML "Cargo.toml" manifest
  ) manifests;

  relative = path: lib.removePrefix ((toString root) + "/") (toString path);

  patchesSrc = lib.cleanSourceWith {
    src = root;
    name = "${name}-patches";
    filter =
      path: _type:
      let
        rel = relative path;
      in
      builtins.any (
        dir: rel == dir || lib.hasPrefix "${dir}/" rel || lib.hasPrefix "${rel}/" dir
      ) usedPatchDirs;
  };

  # Only the members' files: mkDummySrc reads their manifests and target
  # layout at evaluation time. No root manifest or lock; those are written.
  membersSrc = lib.cleanSourceWith {
    src = root;
    name = "${name}-src";
    filter =
      path: _type:
      let
        rel = relative path;
      in
      rel == ".cargo"
      || rel == ".cargo/config.toml"
      || builtins.any (
        dir: rel == dir || lib.hasPrefix "${dir}/" rel || lib.hasPrefix "${rel}/" dir
      ) dirs;
  };

  cargoConfig = root + "/.cargo/config.toml";

  writeRootFiles = ''
    ${lib.optionalString (builtins.pathExists cargoConfig) ''
      mkdir -p $out/.cargo
      cp -f ${cargoConfig} $out/.cargo/config.toml
    ''}
    cp -f ${rootManifestFile} $out/Cargo.toml
    cp -f ${lockFile} $out/Cargo.lock
    rm -rf $out/${hakariDir}
    mkdir -p $out/${hakariDir}/src
    cp ${hakariManifestFile} $out/${hakariDir}/Cargo.toml
    touch $out/${hakariDir}/src/lib.rs
    ${lib.optionalString (usedPatchDirs != [ ]) ''
      cp -rfT ${patchesSrc} $out
      chmod -R +w $out
    ''}
  '';

  # `name version source` of each package in a Cargo.lock.
  lockPackages =
    file:
    "awk '/^\\[\\[package\\]\\]/{if (name) print name\" \"version\" \"source; name=\"\"; version=\"\"; source=\"\"} /^name = /{gsub(/\"/,\"\",$3); name=$3} /^version = /{gsub(/\"/,\"\",$3); version=$3} /^source = /{gsub(/\"/,\"\",$3); source=$3} END{if (name) print name\" \"version\" \"source}' ${file} | sort -u";
in
{
  inherit prunedLock;

  # For buildDepsOnly and buildPackage: builds pass --offline, not --locked,
  # so prove cargo's own lock after the build holds only packages the pruned
  # lock (a subset of the repository's) already pinned.
  lockCheck = {
    preBuild = ''
      cp Cargo.lock "$TMPDIR/pruned-Cargo.lock"
    '';
    postBuild = ''
      ${lockPackages "\"$TMPDIR/pruned-Cargo.lock\""} > "$TMPDIR/pruned-packages"
      ${lockPackages "Cargo.lock"} > "$TMPDIR/resolved-packages"
      unpinned=$(comm -13 "$TMPDIR/pruned-packages" "$TMPDIR/resolved-packages")
      if [ -n "$unpinned" ]; then
        echo "cargo resolved packages the pruned lock does not pin:" >&2
        echo "$unpinned" >&2
        exit 1
      fi
    '';
  };
  # The [patch.crates-io] dirs under vendor/ the members use.
  patchDirs = usedPatchDirs;

  cargoVendorDir = craneLib.vendorCargoDeps {
    cargoLockParsed = prunedLock;
    inherit outputHashes;
  };

  # Stubbed members for buildDepsOnly.
  dummySrc = craneLib.mkDummySrc {
    src = membersSrc;
    cargoLock = lockFile;
    cleanCargoTomlFilter =
      path:
      craneLib.filters.cargoTomlDefault path
      && !(head path == "dev-dependencies")
      && !(length path >= 3 && head path == "target" && elemAt path 2 == "dev-dependencies");
    extraDummyScript = writeRootFiles;
  };

  # Real sources of every member, for buildPackage over the dummy's artifacts.
  src = pkgs.runCommand "${name}-src" { } ''
    cp -rT ${rootDepsSrc} $out
    chmod -R +w $out
    ${lib.concatMapStrings (dir: ''
      rm -rf "$out/${dir}"
      mkdir -p "$out/${dir}"
      cp -rT ${crateDirSrc dir} "$out/${dir}"
      chmod -R +w "$out/${dir}"
      cp -f ${memberManifestFiles.${dir}} "$out/${dir}/Cargo.toml"
    '') dirs}
    ${lib.concatMapStrings (dir: ''
      mkdir -p "$out/${dir}"
      cp -rT ${familyRootSrc dir} "$out/${dir}"
      chmod -R +w "$out/${dir}"
    '') familyRoots}
    ${writeRootFiles}
  '';
}
