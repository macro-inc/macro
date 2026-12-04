import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { DragDropProvider, DragDropSensors } from '@thisbeyond/solid-dnd';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CustomizeSidebarModal } from './customize-sidebar-modal';
import { SidebarPrefsProvider, useSidebarPrefs } from './use-sidebar-prefs';

vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));

beforeEach(() => {
  localStorage.removeItem('macro:sidebar:prefs');
  vi.stubGlobal('scrollTo', vi.fn());
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: HTMLElement) {
      const handle = this.querySelector('[aria-label^="Reorder "]');
      const handles = [
        ...document.querySelectorAll('[aria-label^="Reorder "]'),
      ];
      const index = handle ? handles.indexOf(handle) : -1;
      return new DOMRect(100, 100 + Math.max(index, 0) * 40, 320, 40);
    }
  );
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function Modal() {
  const { prefs } = useSidebarPrefs();
  return (
    <CustomizeSidebarModal
      open
      onOpenChange={() => {}}
      gates={{
        showCustomers: true,
        showNotifications: false,
        showForYou: false,
        showCalls: true,
        showReviews: true,
        showActivity: true,
        showPasswords: false,
        showExternal: true,
        get prefs() {
          return prefs();
        },
      }}
    />
  );
}

describe('sidebar customization drag sorting', () => {
  it('keeps row targets stable and isolates sorting from the app drag provider', async () => {
    const appCollision = vi.fn(() => null);
    const appDragEnd = vi.fn();
    render(() => (
      <DragDropProvider collisionDetector={appCollision} onDragEnd={appDragEnd}>
        <DragDropSensors />
        <SidebarPrefsProvider>
          <Modal />
        </SidebarPrefsProvider>
      </DragDropProvider>
    ));
    const handle = await screen.findByRole('button', {
      name: 'Reorder Drive',
    });
    fireEvent.mouseDown(handle, { button: 0, clientX: 115, clientY: 120 });
    fireEvent.mouseMove(document, { clientX: 115, clientY: 200 });

    const email = screen
      .getByRole('button', { name: 'Reorder Email' })
      .closest<HTMLElement>('.rounded-lg')!;
    const targetTransform = email.style.transform;
    expect(targetTransform).not.toBe('');
    // Repeated moves inside one slot must not alternate the sort preview.
    for (let offset = 0; offset < 5; offset++) {
      fireEvent.mouseMove(document, { clientX: 115 + offset, clientY: 200 });
      expect(email.style.transform).toBe(targetTransform);
    }
    fireEvent.mouseUp(document, { button: 0, clientX: 120, clientY: 200 });
    expect(
      screen
        .getAllByRole('button', { name: /^Reorder / })
        .slice(0, 4)
        .map((button) => button.getAttribute('aria-label'))
    ).toEqual([
      'Reorder Home',
      'Reorder Email',
      'Reorder Chat',
      'Reorder Drive',
    ]);
    expect(appCollision).not.toHaveBeenCalled();
    expect(appDragEnd).not.toHaveBeenCalled();
  });

  it('hides and moves Home like any other item', async () => {
    render(() => (
      <SidebarPrefsProvider>
        <Modal />
      </SidebarPrefsProvider>
    ));
    const home = await screen.findByRole<HTMLInputElement>('checkbox', {
      name: 'Home',
    });
    fireEvent.click(home);
    expect(home.checked).toBe(false);
    fireEvent.keyDown(screen.getByRole('button', { name: 'Reorder Home' }), {
      key: 'ArrowDown',
    });

    const stored = JSON.parse(localStorage.getItem('macro:sidebar:prefs')!);
    expect(stored.hidden).toContain('home');
    expect(stored.order.slice(0, 2)).toEqual(['documents', 'home']);
  });

  it('reloads persisted preferences for each sidebar mount', async () => {
    const mount = () =>
      render(() => (
        <SidebarPrefsProvider>
          <Modal />
        </SidebarPrefsProvider>
      ));
    mount();
    const drive = await screen.findByRole<HTMLInputElement>('checkbox', {
      name: 'Drive',
    });
    expect(drive.checked).toBe(true);
    fireEvent.click(drive);
    expect(drive.checked).toBe(false);
    cleanup();

    mount();
    expect(
      (
        await screen.findByRole<HTMLInputElement>('checkbox', {
          name: 'Drive',
        })
      ).checked
    ).toBe(false);
    cleanup();

    localStorage.removeItem('macro:sidebar:prefs');
    mount();
    expect(
      (
        await screen.findByRole<HTMLInputElement>('checkbox', {
          name: 'Drive',
        })
      ).checked
    ).toBe(true);
  });

  it('keeps Scheduling hidden for existing preferences until explicitly enabled', async () => {
    localStorage.setItem(
      'macro:sidebar:prefs',
      JSON.stringify({ hidden: ['reviews'], order: ['tasks', 'mail'] })
    );
    const mount = () =>
      render(() => (
        <SidebarPrefsProvider>
          <Modal />
        </SidebarPrefsProvider>
      ));
    mount();
    const scheduling = await screen.findByRole<HTMLInputElement>('checkbox', {
      name: 'Scheduling',
    });
    expect(scheduling.checked).toBe(false);
    expect(
      screen.getByRole<HTMLInputElement>('checkbox', { name: 'Calls' }).checked
    ).toBe(true);
    fireEvent.click(scheduling);
    expect(scheduling.checked).toBe(true);
    cleanup();
    mount();
    expect(
      (
        await screen.findByRole<HTMLInputElement>('checkbox', {
          name: 'Scheduling',
        })
      ).checked
    ).toBe(true);
    const stored = JSON.parse(localStorage.getItem('macro:sidebar:prefs')!);
    expect(stored.order).toEqual(['tasks', 'mail']);
    expect(stored.hidden).toEqual(['reviews', 'activity']);
  });

  it('keeps Activity hidden for version 1 preferences until explicitly enabled', async () => {
    localStorage.setItem(
      'macro:sidebar:prefs',
      JSON.stringify({ version: 1, hidden: ['reviews'], order: [] })
    );
    const mount = () =>
      render(() => (
        <SidebarPrefsProvider>
          <Modal />
        </SidebarPrefsProvider>
      ));
    mount();
    const activity = await screen.findByRole<HTMLInputElement>('checkbox', {
      name: 'Activity',
    });
    expect(activity.checked).toBe(false);
    fireEvent.click(activity);
    expect(activity.checked).toBe(true);
    cleanup();
    mount();
    expect(
      (
        await screen.findByRole<HTMLInputElement>('checkbox', {
          name: 'Activity',
        })
      ).checked
    ).toBe(true);
    expect(
      JSON.parse(localStorage.getItem('macro:sidebar:prefs')!).hidden
    ).toEqual(['reviews']);
  });
});
