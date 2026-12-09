# The agent teammate's runtime: @macro-inc/teammate's packages, installed from
# its own bun.lock, with @macro-inc/teammate, @macro-inc/muppet,
# @macro-inc/observability and @macro-inc/agent-portrait (TypeScript source)
# and @macro-inc/sdk (built)
# placed beside them. An agent's repository is the rendered starter agent,
# which imports the teammate package; the launcher links this node_modules
# into it. `transpiler-cache` is Bun's transpiled output of the large files
# the runtime's start loads, so a computer's first start reads it instead of
# transpiling them.
{ pkgs }:
let
  inherit (pkgs) lib;
  # The cache is Bun-version-specific: built with the Bun the agent runs on.
  agentBun = import ./_agent-bun.nix { inherit pkgs; };
  starterAgent = ../../packages/starter-agent;
  teammate = ../../packages/teammate;
  lockSource = lib.fileset.toSource {
    root = teammate;
    fileset = lib.fileset.unions [
      (teammate + "/package.json")
      (teammate + "/bun.lock")
    ];
  };
  # Notes for the people and agents who edit a package, never read at run
  # time: leaving them out keeps a docs-only change from making a new
  # runtime. Every other Markdown file (prompts, guidance) is behavior.
  docNames = [
    "AGENTS.md"
    "CLAUDE.md"
    "README.md"
    "DESIGN.md"
    "PROMPTS.md"
  ];
  # `root`'s files without its node_modules or its docs.
  packageFiles =
    root:
    lib.fileset.difference
      (lib.fileset.difference root (lib.fileset.maybeMissing (root + "/node_modules")))
      (lib.fileset.fileFilter (file: lib.elem file.name docNames) root);
  teammateSource = lib.fileset.toSource {
    root = teammate;
    fileset = packageFiles teammate;
  };
  muppetSource = lib.fileset.toSource {
    root = ../../packages/muppet;
    fileset = packageFiles ../../packages/muppet;
  };
  # Its OpenTelemetry packages are the teammate package's own.
  observabilitySource = lib.fileset.toSource {
    root = ../../packages/observability;
    fileset = lib.fileset.unions [
      ../../packages/observability/package.json
      ../../packages/observability/src
    ];
  };
  # The face an agent draws for itself, as the web app draws it.
  agentPortraitSource = lib.fileset.toSource {
    root = ../../packages/agent-portrait;
    fileset = lib.fileset.unions [
      ../../packages/agent-portrait/package.json
      (lib.fileset.fileFilter (file: !lib.hasSuffix ".test.ts" file.name) ../../packages/agent-portrait/src)
    ];
  };
  sdkSource = lib.fileset.toSource {
    root = ../../packages/sdk;
    fileset = lib.fileset.unions [
      ../../packages/sdk/package.json
      ../../packages/sdk/tsconfig.json
      ../../packages/sdk/tsconfig.build.json
      ../../packages/sdk/scripts/build.ts
      (lib.fileset.difference ../../packages/sdk/src ../../packages/sdk/src/coverage)
      ../../packages/sdk/generated
    ];
  };
  # Fixed-output: the network is allowed and the result is pinned by hash.
  # Lifecycle scripts never run. Any per-platform Claude Code binaries a
  # package brings (~200 MB each) are dropped: the runtime runs none.
  thirdParty = pkgs.stdenvNoCC.mkDerivation {
    pname = "macro-agent-node-modules";
    version = "0";
    src = lockSource;
    nativeBuildInputs = [ pkgs.bun ];
    dontConfigure = true;
    dontFixup = true;
    buildPhase = ''
      runHook preBuild
      export HOME=$TMPDIR BUN_INSTALL_CACHE_DIR=$TMPDIR/cache
      bun install --frozen-lockfile --ignore-scripts --no-progress --backend=copyfile
      rm -rf node_modules/.cache node_modules/@anthropic-ai/claude-agent-sdk-* node_modules/@anthropic-ai/claude-code-*
      runHook postBuild
    '';
    installPhase = ''
      mkdir -p $out
      cp -r node_modules $out/node_modules
    '';
    outputHashMode = "recursive";
    outputHashAlgo = "sha256";
    outputHash = "sha256-FLyqMIyCTPtmlqU0kAWvqPxHc1fnBpRI/6Z/NER7rTY=";
  };
  # The teammate package must run on the muppet this image ships: one that
  # needs a higher muppet API than it has fails here, at evaluation,
  # instead of on every boot of every new agent.
  muppetApiLevel = (lib.importJSON (muppetSource + "/package.json")).apiLevel or 0;
  teammateNeeds = (lib.importJSON (teammate + "/package.json")).muppetApi or 0;
in
assert lib.assertMsg (teammateNeeds <= muppetApiLevel)
  "packages/teammate needs muppet API ${toString teammateNeeds}, but packages/muppet's apiLevel is ${toString muppetApiLevel}: raise muppet's apiLevel (with its api.json entry) first";
let
  # The SDK, built against the packages.
  sdk = pkgs.stdenvNoCC.mkDerivation {
    pname = "macro-agent-sdk";
    version = (lib.importJSON (sdkSource + "/package.json")).version or "0";
    src = sdkSource;
    nativeBuildInputs = [
      pkgs.bun
      pkgs.esbuild
    ];
    dontConfigure = true;
    dontFixup = true;
    buildPhase = ''
      runHook preBuild
      export HOME=$TMPDIR
      # The SDK builds against the teammate package's packages, which carry its
      # build dependencies, so there is one lockfile to fetch.
      ln -s ${thirdParty}/node_modules node_modules
      bun scripts/build.ts
      # Types for everything but the browser calls entry, which needs
      # livekit-client; an agent runs on Node's.
      echo '{"extends":"./tsconfig.build.json","exclude":["node_modules","src/coverage/**","src/calls/browser.ts"]}' > tsconfig.image.json
      bun node_modules/typescript/bin/tsc -p tsconfig.image.json
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      mkdir -p $out
      cp -r package.json dist $out/
      runHook postInstall
    '';
  };
  version = (lib.importJSON (muppetSource + "/package.json")).version or "0";
  # The packages and the built SDK: what changes only with the lockfile or
  # the SDK.
  base = pkgs.stdenvNoCC.mkDerivation {
    pname = "macro-agent-runtime-base";
    inherit version;
    dontUnpack = true;
    dontConfigure = true;
    dontBuild = true;
    installPhase = ''
      runHook preInstall
      mkdir -p $out
      cp -r ${thirdParty}/node_modules $out/node_modules
      chmod -R u+w $out/node_modules
      mkdir -p $out/node_modules/@macro-inc/sdk
      cp -r ${sdk}/package.json ${sdk}/dist $out/node_modules/@macro-inc/sdk/
      runHook postInstall
    '';
  };
  # What changes with the TypeScript: the teammate, muppet and observability
  # sources, the lockfile and the template, laid out as in the runtime. None
  # of its paths is in `base`. Small, so a TypeScript edit rebuilds it in
  # seconds, on this machine rather than a remote builder.
  sources = pkgs.stdenvNoCC.mkDerivation {
    pname = "macro-agent-runtime-sources";
    inherit version;
    preferLocalBuild = true;
    dontUnpack = true;
    dontConfigure = true;
    dontBuild = true;
    installPhase = ''
      runHook preInstall
      mkdir -p $out/node_modules/@macro-inc
      cp -r ${muppetSource} $out/node_modules/@macro-inc/muppet
      cp -r ${teammateSource} $out/node_modules/@macro-inc/teammate
      cp -r ${observabilitySource} $out/node_modules/@macro-inc/observability
      cp -r ${agentPortraitSource} $out/node_modules/@macro-inc/agent-portrait
      cp ${lockSource}/bun.lock $out/bun.lock
      cp ${starterAgent}/package.json $out/template.json
      runHook postInstall
    '';
  };
in
# The runtime: `sources` laid over `base`, then its transpiler cache.
# `just run_local --computers docker` lays them over each other and fills
# the cache the same way outside Nix (`xtask_local`'s
# `teammate_runtime.rs`), so a TypeScript edit packs a new bundle without
# copying the packages through the store. Both halves ran the fixup that
# rewrites shebangs, and the cache is keyed by the files' final contents,
# so it serves them from a computer's workspace link or a runtime bundle
# alike.
pkgs.runCommand "macro-agent-runtime-${version}"
  {
    passthru = { inherit agentBun base sources; };
  }
  ''
    mkdir -p $out
    cp -r ${base}/. $out/
    chmod u+w $out $out/node_modules $out/node_modules/@macro-inc
    cp -r ${sources}/. $out/
    bash ${./files/agent-runtime-prewarm} ${lib.getExe agentBun} $out
  ''
