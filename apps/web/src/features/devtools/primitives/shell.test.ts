import { afterEach, describe, expect, it, vi } from 'vitest';

const STORAGE_KEY = 'macro:devtools:window';

/** The module as a page load gets it: it restores when it is first imported. */
async function loadShell() {
  vi.resetModules();
  return await import('./shell');
}

afterEach(() => {
  localStorage.clear();
});

describe('the persisted devtools window', () => {
  it('restores a window stored before the pill had a place of its own', async () => {
    const stored = {
      open: true,
      minimized: true,
      x: 300,
      y: 200,
      width: 500,
      height: 300,
    };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(stored));

    const { devtoolsWindow } = await loadShell();

    expect({ ...devtoolsWindow }).toEqual(stored);
  });

  it('keeps the pill where it was dragged across a reload', async () => {
    const beforeReload = await loadShell();
    beforeReload.setDevtoolsWindow({ minimized: true });
    beforeReload.setDevtoolsWindow({ pill: { x: 900, y: 40 } });

    const { devtoolsWindow } = await loadShell();

    expect(devtoolsWindow.pill).toEqual({ x: 900, y: 40 });
    expect(devtoolsWindow.minimized).toBe(true);
  });

  it('starts from the defaults when the stored pill is not a place', async () => {
    const { devtoolsWindow: defaults } = await loadShell();
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ ...defaults, x: 999, pill: { x: 'left' } })
    );

    const { devtoolsWindow } = await loadShell();

    expect({ ...devtoolsWindow }).toEqual({ ...defaults });
  });
});
