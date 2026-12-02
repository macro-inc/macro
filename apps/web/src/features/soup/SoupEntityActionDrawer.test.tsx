import type { EntityData } from '@entity';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SoupEntityActionDrawer } from './SoupEntityActionDrawer';

// This project builds without the SVG plugin, so icons render as nothing.
vi.mock('@icon/system/regular/arrow-left.svg', () => ({ default: () => null }));
vi.mock('@icon/system/regular/bell.svg', () => ({ default: () => null }));
vi.mock('@icon/system/regular/check.svg', () => ({ default: () => null }));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => true }));
vi.mock('@core/mobile/virtualKeyboard', () => ({
  virtualKeyboardVisible: () => false,
}));

beforeEach(() => {
  vi.stubGlobal('scrollTo', vi.fn());
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const session = {
  type: 'agent_session',
  id: 's1',
  name: 'Fix flaky tests',
} as EntityData;

function openDrawer(disabled: boolean) {
  render(() => (
    <SoupEntityActionDrawer
      entity={session}
      open
      onOpenChange={() => {}}
      groups={[
        {
          items: [
            {
              id: 'notification-settings',
              label: 'Notification settings',
              onClick: () => {},
              notificationSettingsMenu: {
                subject: 'agent_session',
                preset: 'all',
                enabled: new Set([
                  'agent_session_settled',
                  'agent_session_waiting_for_input',
                  'ping',
                ]),
                targetName: session.name,
                disabled,
                onPreset: vi.fn(),
                onSetKinds: vi.fn(),
              },
            },
          ],
        },
      ]}
    />
  ));
  return screen.getByRole('button', { name: /Notification settings/ });
}

describe('SoupEntityActionDrawer notification settings', () => {
  it('can’t be opened while the settings can’t be changed', () => {
    const entry = openDrawer(true);

    expect((entry as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(entry);
    expect(screen.queryByRole('radio')).toBeNull();
  });

  it('opens its choices once they can be changed', () => {
    fireEvent.click(openDrawer(false));

    expect(screen.getAllByRole('radio').length).toBeGreaterThan(0);
  });
});
