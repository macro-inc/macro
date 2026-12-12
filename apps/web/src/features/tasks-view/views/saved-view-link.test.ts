import { describe, expect, it, vi } from 'vitest';
import { savedViewLink } from './saved-view-link';

vi.mock('@core/util/platform', () => ({ isTauri: () => true }));

const ID = '0b8f3c1e-6a2d-4f5b-9c7e-1d2a3b4c5d6e';

describe('savedViewLink', () => {
  it('links the desktop app to the web origin, not tauri://localhost', () => {
    const link = new URL(savedViewLink(ID) ?? '');
    expect(link.origin).toBe('https://macro.com');
    expect(link.pathname).toBe('/app/component/tasks');
    expect(link.search).toContain(ID);
  });
});
