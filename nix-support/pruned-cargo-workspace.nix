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
# - an empty hakari crate, so third-party features are only what the members ask
#   for;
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
  # Workspace member dirs relative to root; may include hakariDir.
  memberDirs,
  # Real sources of one member dir.
  crateDirSrc,
  # Workspace-root files the members read at build time (.sqlx, assets).
  rootDepsSrc,
  outputHashes,
  hakariDir ? "crates/workspace-hack",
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

  dirs = lib.sort lib.lessThan (lib.unique (filter (dir: dir != hakariDir) memberDirs));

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
    concatMap (manifest: map (entry: entry.key) (filter isWorkspaceEntry (dependencyEntries manifest))) (
      attrValues manifests
    )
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
          dependencies = map dependencyString (dependenciesOf package);
        in
        removeAttrs package [ "dependencies" ]
        // lib.optionalAttrs (dependencies != [ ]) { inherit dependencies; }
      ) reachable
    );
  };

  # ── Root manifest ───────────────────────────────────────────
  lockedSources = lib.unique (concatMap (package: lib.optional (package ? source) package.source) reachable);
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
      workspace = {
        inherit (rootManifest.workspace) resolver;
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

  hakariStubManifest = craneLib.writeTOML "Cargo.toml" {
    package = {
      inherit (hakariManifest.package) name version edition;
      publish = false;
    };
  };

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
      rel == "vendor" || builtins.any (dir: rel == dir || lib.hasPrefix "${dir}/" rel) usedPatchDirs;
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
      builtins.any (dir: rel == dir || lib.hasPrefix "${dir}/" rel || lib.hasPrefix "${rel}/" dir) dirs;
  };

  writeRootFiles = ''
    cp -f ${rootManifestFile} $out/Cargo.toml
    cp -f ${lockFile} $out/Cargo.lock
    rm -rf $out/${hakariDir}
    mkdir -p $out/${hakariDir}/src
    cp ${hakariStubManifest} $out/${hakariDir}/Cargo.toml
    touch $out/${hakariDir}/src/lib.rs
    ${lib.optionalString (usedPatchDirs != [ ]) ''
      cp -rfT ${patchesSrc} $out
      chmod -R +w $out
    ''}
  '';
in
{
  inherit prunedLock;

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
    ${writeRootFiles}
  '';
}
