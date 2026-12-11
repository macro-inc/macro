/** Target operating system for an agent-driven macrod setup prompt. */
export type SetupTargetOs = 'macos' | 'linux' | 'windows';

/** Installation method for an agent-driven macrod setup prompt. */
export type SetupInstallMethod = 'installer' | 'nix';

export const MACROD_INSTALL_SH_URL =
  'https://releases.macro.com/macrod/install.sh';
export const MACROD_INSTALL_PS1_URL =
  'https://releases.macro.com/macrod/install.ps1';

export type RuntimeSetupPromptOptions = {
  os: SetupTargetOs;
  installMethod: SetupInstallMethod;
  /** Optional freeform instructions appended to the end of the prompt. */
  customInstructions?: string;
};

/** Detect the likely target OS from a browser user agent string. */
export function detectSetupTargetOs(userAgent: string): SetupTargetOs {
  if (/windows/i.test(userAgent)) return 'windows';
  if (/linux/i.test(userAgent) && !/android/i.test(userAgent)) return 'linux';
  return 'macos';
}

/**
 * Resolve the effective install method for an OS. Declarative Nix modules
 * apply to macOS and Linux; Windows always uses the PowerShell installer.
 */
export function resolveInstallMethod(
  os: SetupTargetOs,
  requested: SetupInstallMethod
): SetupInstallMethod {
  if (os === 'windows' && requested === 'nix') return 'installer';
  return requested;
}

/**
 * Compose a ready-to-paste setup prompt for a local coding agent (Claude Code,
 * Codex, Cursor, Windsurf, OpenCode, Antigravity, or Gemini CLI) to install
 * macrod, enable its background service, pair and configure MCP + /macro-rc,
 * and hook the live session up to Macro.
 */
export function buildRuntimeSetupPrompt(
  options: RuntimeSetupPromptOptions
): string {
  const method = resolveInstallMethod(options.os, options.installMethod);
  const custom = options.customInstructions?.trim();

  const lines: string[] = [];

  if (method === 'nix') {
    const osLabel = options.os === 'linux' ? 'Linux' : 'macOS';
    lines.push(
      `Set up macrod on this ${osLabel} machine using Nix and connect this live session to Macro:`,
      ''
    );

    if (options.os === 'linux') {
      lines.push(
        '1. Install and enable macrod declaratively with `homeManagerModules.macrod` (Home Manager) or `nixosModules.macrod` (NixOS) by setting `services.macrod.enable = true`, then apply the configuration so the Nix-managed systemd service is running.'
      );
    } else {
      lines.push(
        '1. Install and enable macrod declaratively with `homeManagerModules.macrod` (Home Manager) by setting `services.macrod.enable = true`, then apply the configuration so the Nix-managed launchd service is running.'
      );
    }

    lines.push(
      '2. Skip `macrod service-unit install` because the background service is already managed by Nix.'
    );
  } else if (options.os === 'windows') {
    lines.push(
      'Set up macrod on this Windows machine and connect this live session to Macro:',
      '',
      '1. Install macrod in PowerShell by running:',
      `   irm ${MACROD_INSTALL_PS1_URL} | iex`,
      '2. Ensure the Windows background service is installed and running:',
      '   macrod service-unit install'
    );
  } else {
    const osLabel = options.os === 'linux' ? 'Linux' : 'macOS';
    const serviceLabel =
      options.os === 'linux'
        ? 'Linux systemd user background service'
        : 'macOS LaunchAgent background service';
    lines.push(
      `Set up macrod on this ${osLabel} machine and connect this live session to Macro:`,
      '',
      '1. Install macrod by running:',
      `   curl -fsSL ${MACROD_INSTALL_SH_URL} | sh`,
      `2. Ensure the ${serviceLabel} is installed and running:`,
      '   macrod service-unit install'
    );
  }

  lines.push(
    '3. Pair this machine with Macro and auto-configure MCP + /macro-rc for installed coding agents:',
    '   macrod pair',
    '   macrod setup-mcp',
    '   (If pairing prints a code or approval URL, show it to me and wait until I approve it.)',
    '4. Connect this live session to Macro by running /macro-rc or calling the `macro_remote_connect` MCP tool, then reply with the clickable Macro session link.'
  );

  if (custom) {
    lines.push('', 'Additional instructions:', custom);
  }

  return lines.join('\n');
}
