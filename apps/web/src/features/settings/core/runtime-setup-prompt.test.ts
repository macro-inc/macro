import { describe, expect, it } from 'vitest';
import {
  buildRuntimeSetupPrompt,
  detectSetupTargetOs,
  MACROD_INSTALL_PS1_URL,
  MACROD_INSTALL_SH_URL,
  resolveInstallMethod,
} from './runtime-setup-prompt';

describe('detectSetupTargetOs', () => {
  it('detects Windows, Linux, and macOS user agents and defaults mobile or unknown to macOS', () => {
    expect(
      detectSetupTargetOs(
        'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36'
      )
    ).toBe('windows');
    expect(
      detectSetupTargetOs(
        'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0.0.0'
      )
    ).toBe('linux');
    expect(
      detectSetupTargetOs(
        'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15'
      )
    ).toBe('macos');
    expect(
      detectSetupTargetOs(
        'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36'
      )
    ).toBe('macos');
    expect(detectSetupTargetOs('')).toBe('macos');
  });
});

describe('resolveInstallMethod', () => {
  it('falls back from Nix to the PowerShell installer on Windows while keeping Nix on Unix', () => {
    expect(resolveInstallMethod('windows', 'nix')).toBe('installer');
    expect(resolveInstallMethod('windows', 'installer')).toBe('installer');
    expect(resolveInstallMethod('macos', 'nix')).toBe('nix');
    expect(resolveInstallMethod('linux', 'nix')).toBe('nix');
  });
});

describe('buildRuntimeSetupPrompt', () => {
  it('composes the macOS installer prompt with canonical release URL, service unit, pairing, MCP, and /macro-rc', () => {
    const prompt = buildRuntimeSetupPrompt({
      os: 'macos',
      installMethod: 'installer',
    });

    expect(prompt).toContain(`curl -fsSL ${MACROD_INSTALL_SH_URL} | sh`);
    expect(prompt).toContain('https://releases.macro.com/macrod/install.sh');
    expect(prompt).toContain('macrod service-unit install');
    expect(prompt).toContain('macrod pair');
    expect(prompt).toContain('macrod setup-mcp');
    expect(prompt).toContain('/macro-rc');
    expect(prompt).toContain('macro_remote_connect');
    expect(prompt).not.toContain('install.ps1');
    expect(prompt).not.toContain('homeManagerModules.macrod');
    expect(prompt).not.toContain('Additional instructions:');
  });

  it('composes the Linux installer prompt with systemd service guidance and release install.sh', () => {
    const prompt = buildRuntimeSetupPrompt({
      os: 'linux',
      installMethod: 'installer',
    });

    expect(prompt).toContain(`curl -fsSL ${MACROD_INSTALL_SH_URL} | sh`);
    expect(prompt).toContain('systemd');
    expect(prompt).toContain('macrod service-unit install');
    expect(prompt).toContain('macrod pair');
    expect(prompt).toContain('macrod setup-mcp');
    expect(prompt).toContain('/macro-rc');
    expect(prompt).toContain('macro_remote_connect');
  });

  it('composes the Windows PowerShell prompt with canonical install.ps1 URL', () => {
    const prompt = buildRuntimeSetupPrompt({
      os: 'windows',
      installMethod: 'installer',
    });

    expect(prompt).toContain(`irm ${MACROD_INSTALL_PS1_URL} | iex`);
    expect(prompt).toContain('https://releases.macro.com/macrod/install.ps1');
    expect(prompt).toContain('macrod service-unit install');
    expect(prompt).toContain('macrod pair');
    expect(prompt).toContain('macrod setup-mcp');
    expect(prompt).toContain('/macro-rc');
    expect(prompt).toContain('macro_remote_connect');
    expect(prompt).not.toContain('install.sh');
  });

  it('composes the macOS Nix prompt using homeManagerModules.macrod and skips service-unit install', () => {
    const prompt = buildRuntimeSetupPrompt({
      os: 'macos',
      installMethod: 'nix',
    });

    expect(prompt).toContain('homeManagerModules.macrod');
    expect(prompt).not.toContain('nixosModules.macrod');
    expect(prompt).toContain('Skip `macrod service-unit install`');
    expect(prompt).not.toContain(MACROD_INSTALL_SH_URL);
    expect(prompt).toContain('macrod pair');
    expect(prompt).toContain('macrod setup-mcp');
    expect(prompt).toContain('/macro-rc');
    expect(prompt).toContain('macro_remote_connect');
  });

  it('composes the Linux Nix prompt referencing both homeManagerModules.macrod and nixosModules.macrod', () => {
    const prompt = buildRuntimeSetupPrompt({
      os: 'linux',
      installMethod: 'nix',
    });

    expect(prompt).toContain('homeManagerModules.macrod');
    expect(prompt).toContain('nixosModules.macrod');
    expect(prompt).toContain('Skip `macrod service-unit install`');
    expect(prompt).not.toContain(MACROD_INSTALL_SH_URL);
    expect(prompt).toContain('macrod pair');
    expect(prompt).toContain('macrod setup-mcp');
  });

  it('normalizes Windows + Nix to the PowerShell installer prompt', () => {
    const prompt = buildRuntimeSetupPrompt({
      os: 'windows',
      installMethod: 'nix',
    });

    expect(prompt).toContain(`irm ${MACROD_INSTALL_PS1_URL} | iex`);
    expect(prompt).not.toContain('homeManagerModules.macrod');
    expect(prompt).not.toContain('nixosModules.macrod');
  });

  it('appends trimmed custom instructions and omits empty or whitespace-only instructions', () => {
    const withInstructions = buildRuntimeSetupPrompt({
      os: 'macos',
      installMethod: 'installer',
      customInstructions:
        '  Use ~/projects/app as workspace\nand only configure Claude Code.  ',
    });

    expect(withInstructions).toContain(
      '\n\nAdditional instructions:\nUse ~/projects/app as workspace\nand only configure Claude Code.'
    );

    const withBlank = buildRuntimeSetupPrompt({
      os: 'macos',
      installMethod: 'installer',
      customInstructions: '   \n\t  ',
    });

    expect(withBlank).not.toContain('Additional instructions:');
    expect(withBlank).toBe(
      buildRuntimeSetupPrompt({ os: 'macos', installMethod: 'installer' })
    );
  });
});
