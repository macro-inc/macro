# First-class Home Manager and NixOS modules for `macrod`, exported via
# `flake-parts` + `import-tree`.
#
# Credentials never enter the Nix store: pairing tokens stay in the private
# on-disk config (`~/.macrod/macrod.toml` or `/var/lib/macrod/macrod.toml`,
# mode 0600), and Home Manager merges declarative non-credential settings
# around `[credentials]` during activation.
{
  inputs,
  self,
  lib,
  ...
}:
let
  profileNameType = lib.types.strMatching "^[a-z0-9_-]+$";
  # Absolute filesystem path string (rejects Nix `path` literals that would
  # copy directories into read-only `/nix/store`, relative paths, quotes, and
  # control whitespace that could break systemd/tmpfiles syntax).
  absolutePathType = lib.types.strMatching "^/[^'\"\n\r\t]+$";

  resolveMacrodExe =
    package:
    if (package.meta.mainProgram or null) != null then
      lib.getExe package
    else
      lib.getExe' package "macrod";

  # Systemd `ExecStart=` / `ExecCondition=` escaping per `systemd.syntax(7)`
  # (matches `nixpkgs/nixos/lib/utils.nix`'s `escapeSystemdExecArg`):
  # JSON-double-quoted so `\`, `"`, newlines, and control chars are escaped,
  # with `%` -> `%%` (specifiers) and `$` -> `$$` (env vars).
  escapeSystemdExecArg =
    arg: lib.replaceStrings [ "%" "$" ] [ "%%" "$$" ] (builtins.toJSON (toString arg));

  escapeSystemdExecArgs = lib.concatMapStringsSep " " escapeSystemdExecArg;

  hasCredentialsKey =
    value:
    if builtins.isAttrs value then
      (value ? credentials) || lib.any hasCredentialsKey (builtins.attrValues value)
    else if builtins.isList value then
      lib.any hasCredentialsKey value
    else
      false;

  hasHarnessToken =
    value:
    if builtins.isString value then
      lib.hasInfix "mhns_" value
    else if builtins.isAttrs value then
      lib.any (key: lib.hasInfix "mhns_" key) (builtins.attrNames value)
      || lib.any hasHarnessToken (builtins.attrValues value)
    else if builtins.isList value then
      lib.any hasHarnessToken value
    else
      false;

  hasAgentArg =
    args: builtins.any (arg: arg == "--agent" || lib.hasPrefix "--agent=" arg) args;

  homeManagerModule =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      cfg = config.services.macrod;
      tomlFormat = pkgs.formats.toml { };
      macrodExe = resolveMacrodExe cfg.package;
      macrodDir = "${config.home.homeDirectory}/.macrod";
      logDir = "${macrodDir}/logs";
      targetConfigPath =
        if cfg.profile != null then
          "${macrodDir}/profiles/${cfg.profile}.toml"
        else
          "${macrodDir}/macrod.toml";

      declarativeConfig = lib.recursiveUpdate (
        {
          update.auto = false;
          mcp.auto_start = cfg.autoStart;
        }
        // lib.optionalAttrs (cfg.workspace != null) {
          workspace.path = cfg.workspace;
        }
        // lib.optionalAttrs (cfg.harness != null) {
          harness =
            {
              inherit (cfg.harness) command args;
            }
            // lib.optionalAttrs (cfg.harness.env != { }) {
              inherit (cfg.harness) env;
            };
        }
      ) cfg.extraConfig;

      declarativeToml = tomlFormat.generate "macrod-declarative.toml" declarativeConfig;

      serviceArgs =
        [
          macrodExe
          "service"
          "--ignore-stdin-eof"
        ]
        ++ lib.optionals (cfg.profile != null) [
          "--profile"
          cfg.profile
        ]
        ++ lib.optionals (cfg.agent != null) [
          "--agent"
          cfg.agent
        ]
        ++ lib.optionals (cfg.workspace != null) [
          "--workspace"
          cfg.workspace
        ]
        ++ cfg.extraArgs;

      descriptionSuffix = lib.optionalString (cfg.profile != null) " (${cfg.profile})";
      wantsUnattendedSetup = cfg.agent != null || hasAgentArg cfg.extraArgs;
    in
    {
      options.services.macrod = {
        enable = lib.mkEnableOption "macrod, the Macro agent harness daemon";

        package = lib.mkOption {
          type = lib.types.package;
          default = self.packages.${pkgs.stdenv.hostPlatform.system}.macrod;
          defaultText = lib.literalExpression "macro.packages.\${pkgs.stdenv.hostPlatform.system}.macrod";
          description = "The `macrod` package to install and run.";
        };

        profile = lib.mkOption {
          type = lib.types.nullOr profileNameType;
          default = null;
          example = "work";
          description = ''
            Optional named profile (`~/.macrod/profiles/<name>.toml`). When null,
            uses the default `~/.macrod/macrod.toml`.
          '';
        };

        workspace = lib.mkOption {
          type = lib.types.nullOr absolutePathType;
          default = null;
          example = "/home/demo/work";
          description = "Optional absolute workspace directory path passed to `macrod` and written to `[workspace].path`.";
        };

        agent = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "claude-code";
          description = ''
            Optional agent preset id from `macrod detect-agents` (for example
            `claude-code`, `codex`, `opencode`, or `hermes`). Mutually exclusive
            with `harness`.
          '';
        };

        harness = lib.mkOption {
          type = lib.types.nullOr (
            lib.types.submodule {
              options = {
                command = lib.mkOption {
                  type = lib.types.str;
                  example = "hermes";
                  description = "ACP harness binary to run.";
                };
                args = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [ ];
                  example = [ "acp" ];
                  description = "Arguments passed to the ACP harness binary.";
                };
                env = lib.mkOption {
                  type = lib.types.attrsOf lib.types.str;
                  default = { };
                  description = "Extra environment variables passed to the ACP harness process.";
                };
              };
            }
          );
          default = null;
          description = "Optional explicit `[harness]` configuration. Mutually exclusive with `agent`.";
        };

        autoConfigureMcp = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = ''
            Whether to run an idempotent `macrod setup-mcp --quiet` activation hook
            to register the local `macrod` MCP server and `/macro-rc` command in
            detected coding harnesses (non-fatal if no harnesses are installed).
          '';
        };

        autoStart = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = "Value written to `[mcp].auto_start` in `macrod.toml`.";
        };

        enableService = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = ''
            Whether to configure and enable the user background service
            (`systemd.user.services.macrod` on Linux, `launchd.agents.macrod` on macOS).
          '';
        };

        extraConfig = lib.mkOption {
          type = tomlFormat.type;
          default = { };
          example = {
            herdr.focus = false;
            workspace.repo_url = "https://github.com/org/repo";
          };
          description = ''
            Additional TOML configuration merged into `macrod.toml` during
            activation without overwriting `[credentials]` (note: declarative
            activation reformats `macrod.toml`, stripping hand-written comments
            while preserving all keys and `[credentials]`). Must not contain
            `credentials` keys or `mhns_` tokens (secrets must never enter
            `/nix/store`).
          '';
        };

        extraArgs = lib.mkOption {
          type = lib.types.listOf lib.types.str;
          default = [ ];
          description = "Extra CLI arguments appended to `macrod service`.";
        };
      };

      config = lib.mkIf cfg.enable {
        assertions = [
          {
            assertion = !(hasCredentialsKey cfg.extraConfig);
            message = ''
              services.macrod.extraConfig must not contain `credentials`.
              Declarative Nix files are copied into the world-readable /nix/store.
              Pair this machine interactively (`macrod` or `macrod --profile <name>`)
              so pairing credentials stay private (mode 0600) outside the Nix store.
            '';
          }
          {
            assertion = !(hasHarnessToken {
              inherit (cfg) extraConfig harness extraArgs;
            });
            message = ''
              services.macrod configuration must not contain `mhns_` bearer tokens.
              Declarative Nix files are copied into the world-readable /nix/store.
              Pair this machine interactively (`macrod` or `macrod --profile <name>`)
              so pairing credentials stay private (mode 0600) outside the Nix store.
            '';
          }
          {
            assertion = !(cfg.agent != null && cfg.harness != null);
            message = "services.macrod: set either `agent` or `harness`, not both.";
          }
          {
            assertion = !(cfg.agent != null && (cfg.extraConfig ? harness));
            message = "services.macrod: set either `agent` or `extraConfig.harness`, not both.";
          }
        ];

        home.packages = [ cfg.package ];

        home.activation.macrodConfig = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
          run mkdir -p ${lib.escapeShellArg macrodDir} ${lib.escapeShellArg logDir}
          run chmod 700 ${lib.escapeShellArg macrodDir} ${lib.escapeShellArg logDir}
          ${lib.optionalString (cfg.profile != null) ''
            run mkdir -p ${lib.escapeShellArg "${macrodDir}/profiles"}
            run chmod 700 ${lib.escapeShellArg "${macrodDir}/profiles"}
          ''}
          ${lib.optionalString (cfg.workspace != null) ''
            run mkdir -p ${lib.escapeShellArg cfg.workspace}
          ''}
          run ${pkgs.python3}/bin/python3 ${./_macrod-merge-config.py} \
            ${lib.escapeShellArg (toString declarativeToml)} \
            ${lib.escapeShellArg targetConfigPath}
        '';

        home.activation.macrodSetupMcp = lib.mkIf cfg.autoConfigureMcp (
          lib.hm.dag.entryAfter [ "macrodConfig" "linkGeneration" ] ''
            PATH="${config.home.profileDirectory}/bin''${PATH:+:$PATH}" \
              run ${lib.escapeShellArg macrodExe} setup-mcp --quiet \
              || echo "macrod: setup-mcp skipped or exited non-zero (non-fatal)" >&2
          ''
        );

        systemd.user.services.macrod = lib.mkIf (cfg.enableService && pkgs.stdenv.isLinux) {
          Unit = {
            Description = "Macro agent harness daemon (macrod)${descriptionSuffix}";
            After = [ "network-online.target" ];
            Wants = [ "network-online.target" ];
          }
          // lib.optionalAttrs (!wantsUnattendedSetup) {
            ConditionPathExists = targetConfigPath;
          };
          Service = {
            ExecStart = escapeSystemdExecArgs serviceArgs;
            Restart = "on-failure";
            RestartSec = 5;
            Environment = [ "MACROD_NO_UPDATE=1" ];
          }
          // lib.optionalAttrs (!wantsUnattendedSetup) {
            # Skip starting cleanly until pairing credentials are written so
            # interactive `macrod` does not hit `macrod.toml.lock` contention.
            ExecCondition = escapeSystemdExecArgs [
              "${pkgs.python3}/bin/python3"
              "${./_macrod-merge-config.py}"
              "--check-paired"
              targetConfigPath
            ];
          };
          Install = {
            WantedBy = [ "default.target" ];
          };
        };

        launchd.agents.macrod = lib.mkIf (cfg.enableService && pkgs.stdenv.isDarwin) {
          enable = true;
          config = {
            ProgramArguments = serviceArgs;
            RunAtLoad = true;
            KeepAlive = {
              SuccessfulExit = false;
            };
            ProcessType = "Background";
            EnvironmentVariables = {
              MACROD_NO_UPDATE = "1";
              PATH = lib.mkDefault "${config.home.profileDirectory}/bin:/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin";
            };
            StandardOutPath = "${logDir}/macrod-service.stdout.log";
            StandardErrorPath = "${logDir}/macrod-service.stderr.log";
          };
        };
      };
    };

  nixosModule =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      cfg = config.services.macrod;
      macrodExe = resolveMacrodExe cfg.package;
      defaultConfigPath = "${cfg.stateDir}/macrod.toml";
      configDir = builtins.dirOf cfg.configPath;
      effectiveConfigPath =
        if cfg.profile != null then
          "${cfg.stateDir}/.macrod/profiles/${cfg.profile}.toml"
        else
          cfg.configPath;
      wantsUnattendedSetup = cfg.agent != null || hasAgentArg cfg.extraArgs;

      # `macrod service` treats `--config` and `--profile` as mutually exclusive.
      serviceArgs =
        [
          macrodExe
          "service"
          "--ignore-stdin-eof"
        ]
        ++ (
          if cfg.profile != null then
            [
              "--profile"
              cfg.profile
            ]
          else
            [
              "--config"
              cfg.configPath
            ]
        )
        ++ lib.optionals (cfg.agent != null) [
          "--agent"
          cfg.agent
        ]
        ++ lib.optionals (cfg.workspace != null) [
          "--workspace"
          cfg.workspace
        ]
        ++ cfg.extraArgs;

      hasExternalConfigDir = cfg.profile == null && configDir != cfg.stateDir;

      readWritePaths = lib.unique (
        [ cfg.stateDir ]
        ++ lib.optional (cfg.workspace != null) cfg.workspace
        ++ lib.optional hasExternalConfigDir configDir
      );
    in
    {
      options.services.macrod = {
        enable = lib.mkEnableOption "macrod, the Macro agent harness daemon";

        package = lib.mkOption {
          type = lib.types.package;
          default = self.packages.${pkgs.stdenv.hostPlatform.system}.macrod;
          defaultText = lib.literalExpression "macro.packages.\${pkgs.stdenv.hostPlatform.system}.macrod";
          description = "The `macrod` package to install and run.";
        };

        user = lib.mkOption {
          type = lib.types.str;
          default = "macrod";
          description = "System user account under which `macrod` runs.";
        };

        group = lib.mkOption {
          type = lib.types.str;
          default = "macrod";
          description = "System group under which `macrod` runs.";
        };

        createUser = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = "Whether to create the `user` and `group` automatically.";
        };

        stateDir = lib.mkOption {
          type = absolutePathType;
          default = "/var/lib/macrod";
          description = "Absolute private state directory and `HOME` for the `macrod` service.";
        };

        configPath = lib.mkOption {
          type = absolutePathType;
          default = defaultConfigPath;
          defaultText = lib.literalExpression ''"''${config.services.macrod.stateDir}/macrod.toml"'';
          description = ''
            Absolute path to `macrod.toml` when `profile` is null. Pairing
            credentials live in this file on disk (outside `/nix/store`).
          '';
        };

        profile = lib.mkOption {
          type = lib.types.nullOr profileNameType;
          default = null;
          example = "server";
          description = ''
            Optional named profile (`$HOME/.macrod/profiles/<name>.toml`). When set,
            passed via `--profile` instead of `--config` (mutually exclusive with a
            custom `configPath`).
          '';
        };

        agent = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "claude-code";
          description = ''
            Optional agent preset id passed to `macrod service --agent <id>`. When
            null (and `--agent` is not in `extraArgs`), `macrod.service` waits for
            the config file to exist before starting so first boot does not
            crash-loop before pairing.
          '';
        };

        workspace = lib.mkOption {
          type = lib.types.nullOr absolutePathType;
          default = null;
          example = "/var/lib/macrod/workspace";
          description = "Optional absolute workspace directory passed to `macrod service --workspace` and added to `ReadWritePaths`.";
        };

        path = lib.mkOption {
          type = lib.types.listOf lib.types.package;
          default = [ ];
          example = lib.literalExpression "[ pkgs.git pkgs.nodejs ]";
          description = "Extra packages added to the `macrod` systemd service `PATH` (for example `git` or local agent CLIs).";
        };

        extraArgs = lib.mkOption {
          type = lib.types.listOf lib.types.str;
          default = [ ];
          description = "Extra CLI arguments appended to `macrod service`.";
        };
      };

      config = lib.mkIf cfg.enable {
        assertions = [
          {
            assertion = !(cfg.profile != null && cfg.configPath != defaultConfigPath);
            message = "services.macrod: set either `profile` or a custom `configPath`, not both.";
          }
          {
            assertion = !(cfg.agent != null && hasAgentArg cfg.extraArgs);
            message = "services.macrod: set `agent` or pass `--agent` in `extraArgs`, not both.";
          }
          {
            assertion = !(hasHarnessToken cfg.extraArgs);
            message = "services.macrod.extraArgs must not contain `mhns_` bearer tokens.";
          }
        ];

        environment.systemPackages = [ cfg.package ];

        users.users.${cfg.user} = lib.mkIf cfg.createUser {
          isSystemUser = true;
          group = cfg.group;
          home = cfg.stateDir;
          createHome = true;
          description = "Macro agent harness daemon user";
        };

        users.groups.${cfg.group} = lib.mkIf cfg.createUser { };

        systemd.tmpfiles.rules =
          [
            "d '${cfg.stateDir}' 0700 ${cfg.user} ${cfg.group} -"
          ]
          ++ lib.optional hasExternalConfigDir "d '${configDir}' 0700 ${cfg.user} ${cfg.group} -"
          ++ lib.optional (cfg.workspace != null) "d '${cfg.workspace}' 0750 ${cfg.user} ${cfg.group} -";

        systemd.services.macrod = {
          description = "Macro agent harness daemon (macrod)${lib.optionalString (cfg.profile != null) " (${cfg.profile})"}";
          wantedBy = [ "multi-user.target" ];
          after = [ "network-online.target" ];
          wants = [ "network-online.target" ];
          path = cfg.path;
          environment = {
            HOME = cfg.stateDir;
            MACROD_NO_UPDATE = "1";
          };
          unitConfig = lib.optionalAttrs (!wantsUnattendedSetup) {
            ConditionPathExists = effectiveConfigPath;
          };
          serviceConfig = {
            Type = "simple";
            User = cfg.user;
            Group = cfg.group;
            WorkingDirectory = if cfg.workspace != null then cfg.workspace else cfg.stateDir;
            ExecStart = escapeSystemdExecArgs serviceArgs;
            Restart = "on-failure";
            RestartSec = 5;
            ProtectSystem = "strict";
            ReadWritePaths = readWritePaths;
            PrivateTmp = true;
            NoNewPrivileges = true;
            UMask = "0077";
          };
        };
      };
    };
in
{
  flake.homeManagerModules.macrod = homeManagerModule;
  flake.nixosModules.macrod = nixosModule;

  perSystem =
    {
      pkgs,
      lib,
      ...
    }:
    let
      evalHm =
        targetSystem: moduleConfig:
        inputs.home-manager.lib.homeManagerConfiguration {
          pkgs = import inputs.nixpkgs { system = targetSystem; };
          modules = [
            homeManagerModule
            {
              home.username = "demo";
              home.homeDirectory =
                if lib.hasSuffix "-darwin" targetSystem then "/Users/demo" else "/home/demo";
              home.stateVersion = "25.05";
            }
            moduleConfig
          ];
        };

      evalNixos =
        moduleConfig:
        inputs.nixpkgs.lib.nixosSystem {
          system = "x86_64-linux";
          modules = [
            nixosModule
            {
              system.stateVersion = "25.05";
              fileSystems."/" = {
                device = "/dev/null";
                fsType = "ext4";
              };
              boot.loader.grub.enable = false;
            }
            moduleConfig
          ];
        };

      hmLinux = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          workspace = "/home/demo/work";
          autoStart = true;
          autoConfigureMcp = true;
          extraConfig = {
            herdr.focus = true;
          };
        };
      };

      hmLinuxProfile = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          profile = "work";
          workspace = "/home/demo/work-profile";
          harness = {
            command = "hermes";
            args = [ "acp" ];
            env = {
              FOO = "bar";
            };
          };
          autoStart = false;
          autoConfigureMcp = false;
        };
      };

      hmLinuxEscaping = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          workspace = "/home/demo/a b%c$d";
          extraArgs = [
            "--flag=it's %u $HOME"
            "line1\nline2"
          ];
        };
      };

      hmDarwin = evalHm "aarch64-darwin" {
        services.macrod = {
          enable = true;
          workspace = "/Users/demo/work";
          autoConfigureMcp = true;
        };
      };

      hmRejectCredentials = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          extraConfig = {
            credentials = {
              harness_id = "00000000-0000-0000-0000-000000000000";
              token = "mhns_should_be_rejected";
            };
          };
        };
      };

      hmRejectNestedCredentials = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          extraConfig = {
            nested = {
              credentials = {
                foo = "bar";
              };
            };
          };
        };
      };

      hmRejectTokenInEnv = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          harness = {
            command = "hermes";
            args = [ "acp" ];
            env = {
              LEAK = "mhns_secret_leak";
            };
          };
        };
      };

      hmRejectAgentAndHarness = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          agent = "claude-code";
          harness = {
            command = "hermes";
            args = [ "acp" ];
          };
        };
      };

      hmRejectRelativeWorkspace = evalHm "x86_64-linux" {
        services.macrod = {
          enable = true;
          workspace = "relative/path";
        };
      };

      nixosDefault = evalNixos {
        services.macrod = {
          enable = true;
          workspace = "/var/lib/macrod/work";
        };
      };

      nixosWithAgent = evalNixos {
        services.macrod = {
          enable = true;
          workspace = "/var/lib/macrod/work";
          agent = "claude-code";
          path = [ pkgs.git ];
        };
      };

      nixosExternalConfig = evalNixos {
        services.macrod = {
          enable = true;
          configPath = "/etc/macrod/macrod.toml";
          workspace = "/var/lib/macrod/work";
        };
      };

      nixosProfileNoCreateUser = evalNixos {
        services.macrod = {
          enable = true;
          user = "svc-macrod";
          group = "svc-macrod";
          createUser = false;
          stateDir = "/srv/macrod";
          profile = "prod-runner";
        };
      };

      nixosRejectProfileAndConfigPath = evalNixos {
        services.macrod = {
          enable = true;
          profile = "prod-runner";
          configPath = "/etc/macrod/macrod.toml";
        };
      };

      failedAssertions = cfg: builtins.filter (a: !a.assertion) cfg.config.assertions;

      asFlatString =
        value:
        builtins.unsafeDiscardStringContext (
          if builtins.isList value then lib.concatStringsSep "\n" (map toString value) else toString value
        );

      linuxExecStart = asFlatString hmLinux.config.systemd.user.services.macrod.Service.ExecStart;
      linuxExecCondition = asFlatString hmLinux.config.systemd.user.services.macrod.Service.ExecCondition;
      linuxProfileExecStart = asFlatString hmLinuxProfile.config.systemd.user.services.macrod.Service.ExecStart;
      linuxEscapedExecStart = asFlatString hmLinuxEscaping.config.systemd.user.services.macrod.Service.ExecStart;
      darwinArgs = map builtins.unsafeDiscardStringContext hmDarwin.config.launchd.agents.macrod.config.ProgramArguments;
      nixosDefaultExecStart = asFlatString nixosDefault.config.systemd.services.macrod.serviceConfig.ExecStart;
      nixosWithAgentExecStart = asFlatString nixosWithAgent.config.systemd.services.macrod.serviceConfig.ExecStart;
      nixosProfileExecStart = asFlatString nixosProfileNoCreateUser.config.systemd.services.macrod.serviceConfig.ExecStart;

      linuxActivationConfigScript = builtins.unsafeDiscardStringContext hmLinux.config.home.activation.macrodConfig.data;
      linuxActivationMcpScript = builtins.unsafeDiscardStringContext hmLinux.config.home.activation.macrodSetupMcp.data;

      tomlFormat = pkgs.formats.toml { };
      sampleDeclarativeToml = tomlFormat.generate "sample-declarative.toml" {
        update.auto = false;
        mcp.auto_start = false;
        workspace = {
          path = "/home/demo/work";
          repo_url = "https://github.com/org/repo";
        };
        herdr.focus = true;
      };
      sampleNoWorkspaceToml = tomlFormat.generate "sample-no-workspace.toml" {
        update.auto = false;
        mcp.auto_start = true;
      };
      sampleBadCredentialsToml = tomlFormat.generate "sample-bad-credentials.toml" {
        credentials = {
          harness_id = "00000000-0000-0000-0000-000000000000";
          token = "mhns_forbidden";
        };
      };
      sampleNestedCredentialsToml = tomlFormat.generate "sample-nested-credentials.toml" {
        nested.credentials.value = "nope";
      };
      sampleBadEnvTokenToml = tomlFormat.generate "sample-bad-env-token.toml" {
        harness = {
          command = "hermes";
          args = [ "acp" ];
          env.LEAK = "mhns_env_secret";
        };
      };
    in
    {
      checks.macrod-nix-modules =
        assert lib.assertMsg (failedAssertions hmLinux == [ ])
          "hmLinux assertions failed: ${builtins.toJSON (failedAssertions hmLinux)}";
        assert lib.assertMsg (hmLinux.config.services.macrod.package.pname == "macrod")
          "hmLinux default package pname mismatch: ${hmLinux.config.services.macrod.package.pname}";
        assert lib.assertMsg (lib.hasInfix ''/bin/macrod" "service" "--ignore-stdin-eof" "--workspace" "/home/demo/work"'' linuxExecStart)
          "hmLinux ExecStart mismatch: ${linuxExecStart}";
        assert lib.assertMsg (hmLinux.config.systemd.user.services.macrod.Unit.ConditionPathExists == "/home/demo/.macrod/macrod.toml")
          "hmLinux ConditionPathExists mismatch";
        assert lib.assertMsg (lib.hasInfix ''"--check-paired" "/home/demo/.macrod/macrod.toml"'' linuxExecCondition)
          "hmLinux ExecCondition mismatch: ${linuxExecCondition}";
        assert lib.assertMsg (hmLinux.config.systemd.user.services.macrod.Service.Restart == "on-failure")
          "hmLinux Restart mismatch";
        assert lib.assertMsg (hmLinux.config.systemd.user.services.macrod.Service.RestartSec == 5)
          "hmLinux RestartSec mismatch";
        assert lib.assertMsg (lib.hasInfix "setup-mcp --quiet" linuxActivationMcpScript)
          "hmLinux autoConfigureMcp hook missing setup-mcp --quiet";
        assert lib.assertMsg (lib.hasInfix "/bin" linuxActivationMcpScript)
          "hmLinux autoConfigureMcp hook missing profile bin PATH";
        assert lib.assertMsg (!(lib.hasInfix "mhns_" linuxActivationConfigScript))
          "hmLinux activation script must not embed credentials";

        assert lib.assertMsg (failedAssertions hmLinuxEscaping == [ ])
          "hmLinuxEscaping assertions failed";
        assert lib.assertMsg (lib.hasInfix ''"/home/demo/a b%%c$$d"'' linuxEscapedExecStart)
          "hmLinuxEscaping failed to escape % and $: ${linuxEscapedExecStart}";
        assert lib.assertMsg (lib.hasInfix ''"--flag=it's %%u $$HOME"'' linuxEscapedExecStart)
          "hmLinuxEscaping failed to escape quote/specifier/env: ${linuxEscapedExecStart}";
        assert lib.assertMsg (lib.hasInfix ''"line1\nline2"'' linuxEscapedExecStart && !(lib.hasInfix "\n" linuxEscapedExecStart))
          "hmLinuxEscaping failed to escape newline: ${linuxEscapedExecStart}";

        assert lib.assertMsg (failedAssertions hmLinuxProfile == [ ])
          "hmLinuxProfile assertions failed";
        assert lib.assertMsg (lib.hasInfix ''"--profile" "work"'' linuxProfileExecStart)
          "hmLinuxProfile missing --profile work: ${linuxProfileExecStart}";
        assert lib.assertMsg (!(hmLinuxProfile.config.home.activation ? macrodSetupMcp))
          "hmLinuxProfile should omit macrodSetupMcp when autoConfigureMcp = false";

        assert lib.assertMsg (failedAssertions hmDarwin == [ ])
          "hmDarwin assertions failed: ${builtins.toJSON (failedAssertions hmDarwin)}";
        assert lib.assertMsg (hmDarwin.config.services.macrod.package.pname == "macrod")
          "hmDarwin default package pname mismatch: ${hmDarwin.config.services.macrod.package.pname}";
        assert lib.assertMsg (hmDarwin.config.launchd.agents.macrod.enable)
          "hmDarwin launchd agent not enabled";
        assert lib.assertMsg (hmDarwin.config.launchd.agents.macrod.config.RunAtLoad == true)
          "hmDarwin RunAtLoad mismatch";
        assert lib.assertMsg (hmDarwin.config.launchd.agents.macrod.config.KeepAlive.SuccessfulExit == false)
          "hmDarwin KeepAlive.SuccessfulExit mismatch";
        assert lib.assertMsg (lib.hasSuffix "/bin/macrod" (builtins.head darwinArgs))
          "hmDarwin ProgramArguments[0] mismatch: ${builtins.head darwinArgs}";
        assert lib.assertMsg (builtins.elem "--ignore-stdin-eof" darwinArgs)
          "hmDarwin ProgramArguments missing --ignore-stdin-eof";
        assert lib.assertMsg (lib.hasInfix "/opt/homebrew/bin" hmDarwin.config.launchd.agents.macrod.config.EnvironmentVariables.PATH)
          "hmDarwin PATH missing default search dirs";

        assert lib.assertMsg (!(builtins.tryEval hmRejectCredentials.config.home.username).success)
          "hmRejectCredentials must fail Home Manager assertion check";
        assert lib.assertMsg (!(builtins.tryEval hmRejectNestedCredentials.config.home.username).success)
          "hmRejectNestedCredentials must fail Home Manager assertion check";
        assert lib.assertMsg (!(builtins.tryEval hmRejectTokenInEnv.config.home.username).success)
          "hmRejectTokenInEnv must fail Home Manager assertion check";
        assert lib.assertMsg (!(builtins.tryEval hmRejectAgentAndHarness.config.home.username).success)
          "hmRejectAgentAndHarness must fail Home Manager assertion check";
        assert lib.assertMsg (!(builtins.tryEval hmRejectRelativeWorkspace.config.services.macrod.workspace).success)
          "hmRejectRelativeWorkspace must fail absolutePathType validation";

        assert lib.assertMsg (nixosDefault.config.services.macrod.package.pname == "macrod")
          "nixosDefault package pname mismatch: ${nixosDefault.config.services.macrod.package.pname}";
        assert lib.assertMsg (lib.hasInfix ''/bin/macrod" "service" "--ignore-stdin-eof" "--config" "/var/lib/macrod/macrod.toml" "--workspace" "/var/lib/macrod/work"'' nixosDefaultExecStart)
          "nixosDefault ExecStart mismatch: ${nixosDefaultExecStart}";
        assert lib.assertMsg (nixosDefault.config.systemd.services.macrod.unitConfig.ConditionPathExists == "/var/lib/macrod/macrod.toml")
          "nixosDefault must guard startup with ConditionPathExists when agent is unset";
        assert lib.assertMsg (nixosDefault.config.systemd.services.macrod.serviceConfig.Restart == "on-failure")
          "nixosDefault Restart mismatch";
        assert lib.assertMsg (nixosDefault.config.systemd.services.macrod.serviceConfig.RestartSec == 5)
          "nixosDefault RestartSec mismatch";
        assert lib.assertMsg (nixosDefault.config.systemd.services.macrod.serviceConfig.ProtectSystem == "strict")
          "nixosDefault ProtectSystem mismatch";
        assert lib.assertMsg (nixosDefault.config.systemd.services.macrod.serviceConfig.PrivateTmp == true)
          "nixosDefault PrivateTmp mismatch";
        assert lib.assertMsg (nixosDefault.config.systemd.services.macrod.serviceConfig.NoNewPrivileges == true)
          "nixosDefault NoNewPrivileges mismatch";
        assert lib.assertMsg (nixosDefault.config.systemd.services.macrod.serviceConfig.UMask == "0077")
          "nixosDefault UMask mismatch";
        assert lib.assertMsg (
          builtins.elem "/var/lib/macrod" nixosDefault.config.systemd.services.macrod.serviceConfig.ReadWritePaths
          && builtins.elem "/var/lib/macrod/work" nixosDefault.config.systemd.services.macrod.serviceConfig.ReadWritePaths
        ) "nixosDefault ReadWritePaths mismatch";
        assert lib.assertMsg (nixosDefault.config.users.users.macrod.isSystemUser)
          "nixosDefault must create macrod system user";

        assert lib.assertMsg (lib.hasInfix ''"--agent" "claude-code"'' nixosWithAgentExecStart)
          "nixosWithAgent ExecStart missing --agent: ${nixosWithAgentExecStart}";
        assert lib.assertMsg (!(nixosWithAgent.config.systemd.services.macrod.unitConfig ? ConditionPathExists))
          "nixosWithAgent must omit ConditionPathExists when agent is set";

        assert lib.assertMsg (builtins.elem "/etc/macrod" nixosExternalConfig.config.systemd.services.macrod.serviceConfig.ReadWritePaths)
          "nixosExternalConfig missing /etc/macrod in ReadWritePaths";
        assert lib.assertMsg (builtins.elem "d '/etc/macrod' 0700 macrod macrod -" nixosExternalConfig.config.systemd.tmpfiles.rules)
          "nixosExternalConfig missing /etc/macrod in systemd.tmpfiles.rules";

        assert lib.assertMsg (lib.hasInfix ''"--profile" "prod-runner"'' nixosProfileExecStart)
          "nixosProfileNoCreateUser missing --profile: ${nixosProfileExecStart}";
        assert lib.assertMsg (!(lib.hasInfix "--config" nixosProfileExecStart))
          "nixosProfileNoCreateUser must not pass --config alongside --profile: ${nixosProfileExecStart}";
        assert lib.assertMsg (nixosProfileNoCreateUser.config.systemd.services.macrod.unitConfig.ConditionPathExists == "/srv/macrod/.macrod/profiles/prod-runner.toml")
          "nixosProfileNoCreateUser ConditionPathExists mismatch";
        assert lib.assertMsg (!(nixosProfileNoCreateUser.config.users.users ? "svc-macrod"))
          "nixosProfileNoCreateUser must not create user when createUser = false";

        assert lib.assertMsg (builtins.length (failedAssertions nixosRejectProfileAndConfigPath) == 1)
          "nixosRejectProfileAndConfigPath must fail exactly one assertion";

        pkgs.runCommand "macrod-nix-modules-check"
          {
            nativeBuildInputs = [ pkgs.python3 ];
          }
          ''
            set -euo pipefail

            # 1. Existing paired macrod.toml: merge declarative settings while
            #    preserving [credentials] verbatim and enforcing 0600 permissions.
            work="$TMPDIR/existing"
            mkdir -p "$work/.macrod"
            cat > "$work/.macrod/macrod.toml" <<'EOF'
            [credentials]
            harness_id = "0198a4cc-e138-7670-9e4b-123456789abc"
            token = "mhns_test_secret_token"

            [harness]
            command = "claude-agent-acp"
            args = []

            [workspace]
            path = "/old/path"
            EOF
            chmod 600 "$work/.macrod/macrod.toml"

            python3 ${./_macrod-merge-config.py} \
              ${sampleDeclarativeToml} \
              "$work/.macrod/macrod.toml"

            python3 ${./_macrod-merge-config.py} --check-paired "$work/.macrod/macrod.toml"

            python3 - "$work/.macrod/macrod.toml" <<'PY'
            import os, stat, sys, tomllib

            path = sys.argv[1]
            mode = stat.S_IMODE(os.stat(path).st_mode)
            assert mode == 0o600, f"expected 0600, got {oct(mode)}"

            with open(path, "rb") as f:
                data = tomllib.load(f)

            assert data["credentials"] == {
                "harness_id": "0198a4cc-e138-7670-9e4b-123456789abc",
                "token": "mhns_test_secret_token",
            }, data
            assert data["harness"] == {"command": "claude-agent-acp", "args": []}, data
            assert data["workspace"] == {
                "path": "/home/demo/work",
                "repo_url": "https://github.com/org/repo",
            }, data
            assert data["mcp"] == {"auto_start": False}, data
            assert data["update"] == {"auto": False}, data
            assert data["herdr"] == {"focus": True}, data
            PY

            # 2. Fresh home with profile creates 0700 .macrod AND 0700 profiles dir, 0600 config.
            fresh="$TMPDIR/fresh"
            python3 ${./_macrod-merge-config.py} \
              ${sampleDeclarativeToml} \
              "$fresh/.macrod/profiles/work.toml"

            if python3 ${./_macrod-merge-config.py} --check-paired "$fresh/.macrod/profiles/work.toml"; then
              echo "FAIL: --check-paired returned 0 for unpaired config" >&2
              exit 1
            fi

            python3 - "$fresh/.macrod/profiles/work.toml" <<'PY'
            import os, stat, sys, tomllib

            path = sys.argv[1]
            profiles_dir = os.path.dirname(path)
            macrod_dir = os.path.dirname(profiles_dir)
            assert stat.S_IMODE(os.stat(macrod_dir).st_mode) == 0o700
            assert stat.S_IMODE(os.stat(profiles_dir).st_mode) == 0o700
            assert stat.S_IMODE(os.stat(path).st_mode) == 0o600
            with open(path, "rb") as f:
                data = tomllib.load(f)
            assert "credentials" not in data
            assert data["workspace"]["path"] == "/home/demo/work"
            PY

            # 3. Fresh home without workspace does not create an incomplete config.
            minimal="$TMPDIR/minimal"
            python3 ${./_macrod-merge-config.py} \
              ${sampleNoWorkspaceToml} \
              "$minimal/.macrod/macrod.toml"
            test ! -e "$minimal/.macrod/macrod.toml"

            # 4. TOML 1.0 edge cases: quotes, backslashes, newlines, empty string, and \x7f (DEL).
            special="$TMPDIR/special"
            mkdir -p "$special/.macrod"
            python3 - "$special/decl.toml" <<'PY'
            import sys
            with open(sys.argv[1], "w", encoding="utf-8") as f:
                f.write('[workspace]\npath = "/home/demo/work"\n\n')
                f.write('[harness]\ncommand = "hermes"\nargs = ["a\\"b", "c\\\\d", "e\\nf", "", "\\u007f"]\n')
            PY
            python3 ${./_macrod-merge-config.py} "$special/decl.toml" "$special/.macrod/macrod.toml"
            python3 - "$special/.macrod/macrod.toml" <<'PY'
            import sys, tomllib
            with open(sys.argv[1], "rb") as f:
                data = tomllib.load(f)
            assert data["harness"]["args"] == ['a"b', 'c\\d', 'e\nf', "", "\x7f"], data
            PY

            # 5. Corrupt existing macrod.toml fails cleanly (no Traceback) and stays untouched.
            corrupt="$TMPDIR/corrupt"
            mkdir -p "$corrupt/.macrod"
            printf 'not valid toml = [[[\n' > "$corrupt/.macrod/macrod.toml"
            chmod 600 "$corrupt/.macrod/macrod.toml"
            if err="$(python3 ${./_macrod-merge-config.py} ${sampleDeclarativeToml} "$corrupt/.macrod/macrod.toml" 2>&1)"; then
              echo "FAIL: corrupt TOML was accepted" >&2
              exit 1
            fi
            case "$err" in
              *Traceback*)
                echo "FAIL: corrupt TOML printed raw traceback: $err" >&2
                exit 1
                ;;
              *"not valid TOML"*) ;;
              *)
                echo "FAIL: unexpected corrupt TOML error: $err" >&2
                exit 1
                ;;
            esac
            grep -qxF 'not valid toml = [[[' "$corrupt/.macrod/macrod.toml"

            # 6. Symlink, dangling symlink, FIFO, and symlinked parent dir are all rejected.
            sym="$TMPDIR/symlink-tests"
            mkdir -p "$sym/victim-dir" "$sym/real-dir" "$sym/case-target/.macrod" "$sym/case-dangling/.macrod" "$sym/case-fifo/.macrod"
            chmod 755 "$sym/real-dir"
            cat > "$sym/victim-dir/victim.toml" <<'EOF'
            [credentials]
            harness_id = "0198a4cc-e138-7670-9e4b-123456789abc"
            token = "mhns_victim_secret"
            EOF
            ln -s "$sym/victim-dir/victim.toml" "$sym/case-target/.macrod/macrod.toml"
            if python3 ${./_macrod-merge-config.py} ${sampleDeclarativeToml} "$sym/case-target/.macrod/macrod.toml" 2>/dev/null; then
              echo "FAIL: symlinked target was followed" >&2
              exit 1
            fi
            test -L "$sym/case-target/.macrod/macrod.toml"
            if python3 ${./_macrod-merge-config.py} --check-paired "$sym/case-target/.macrod/macrod.toml" 2>/dev/null; then
              echo "FAIL: --check-paired followed symlink" >&2
              exit 1
            fi

            ln -s "$sym/does-not-exist.toml" "$sym/case-dangling/.macrod/macrod.toml"
            if python3 ${./_macrod-merge-config.py} ${sampleDeclarativeToml} "$sym/case-dangling/.macrod/macrod.toml" 2>/dev/null; then
              echo "FAIL: dangling symlink target was overwritten" >&2
              exit 1
            fi
            test -L "$sym/case-dangling/.macrod/macrod.toml"

            mkfifo "$sym/case-fifo/.macrod/macrod.toml"
            if python3 ${./_macrod-merge-config.py} ${sampleDeclarativeToml} "$sym/case-fifo/.macrod/macrod.toml" 2>/dev/null; then
              echo "FAIL: FIFO target was accepted" >&2
              exit 1
            fi

            ln -s "$sym/real-dir" "$sym/sym-macrod"
            if python3 ${./_macrod-merge-config.py} ${sampleDeclarativeToml} "$sym/sym-macrod/macrod.toml" 2>/dev/null; then
              echo "FAIL: symlinked parent directory was followed" >&2
              exit 1
            fi
            python3 - "$sym/real-dir" <<'PY'
            import os, stat, sys
            assert stat.S_IMODE(os.stat(sys.argv[1]).st_mode) == 0o755
            PY

            # 7. Declarative TOML containing top-level/nested [credentials] or mhns_ token is rejected.
            for bad in ${sampleBadCredentialsToml} ${sampleNestedCredentialsToml} ${sampleBadEnvTokenToml}; do
              if python3 ${./_macrod-merge-config.py} "$bad" "$fresh/.macrod/rejected.toml" 2>/dev/null; then
                echo "FAIL: merge script accepted forbidden secret config $bad" >&2
                exit 1
              fi
              test ! -e "$fresh/.macrod/rejected.toml"
            done

            touch "$out"
          '';
    };
}
