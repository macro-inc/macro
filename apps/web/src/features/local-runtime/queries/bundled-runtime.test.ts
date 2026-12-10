import type { MacrodSupport } from '@macro/tauri/macrod';
import { describe, expect, it, vi } from 'vitest';
import { probeBundledRuntime } from './bundled-runtime';

const SUPPORTED: MacrodSupport = {
  supported: true,
  defaultWorkspace: '/home/me/Macro',
};

describe('probeBundledRuntime', () => {
  it('offers this computer on a desktop build that bundles macrod', async () => {
    await expect(
      probeBundledRuntime({
        isDesktop: () => true,
        support: async () => SUPPORTED,
      })
    ).resolves.toEqual({
      kind: 'available',
      defaultWorkspace: '/home/me/Macro',
    });
  });

  it('falls back to the install steps on a desktop build without macrod', async () => {
    await expect(
      probeBundledRuntime({
        isDesktop: () => true,
        support: async () => ({ supported: false, defaultWorkspace: null }),
      })
    ).resolves.toEqual({ kind: 'unavailable' });
  });

  it('falls back to the install steps when an older build lacks the command', async () => {
    await expect(
      probeBundledRuntime({
        isDesktop: () => true,
        support: async () => {
          throw new Error('Command macrod_support not found');
        },
      })
    ).resolves.toEqual({ kind: 'unavailable' });
  });

  it('never asks the desktop bridge on the web', async () => {
    const support = vi.fn(async () => SUPPORTED);
    await expect(
      probeBundledRuntime({ isDesktop: () => false, support })
    ).resolves.toEqual({ kind: 'unavailable' });
    expect(support).not.toHaveBeenCalled();
  });
});
