// The mute choices are drawn by `@notifications/components/NotificationMuteMenu`
// and tested here, in the row menu and the phone page that host them: the
// notifications test project builds without the SVG plugin the menu's icons
// need.
import {
  ContextMenuContent,
  ContextMenuTrigger,
} from '@core/component/ContextMenu';
import { ContextMenu } from '@kobalte/core/context-menu';
import {
  type NotificationMuteMenuProps,
  NotificationMuteOptions,
} from '@notifications/components/NotificationMuteMenu';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { SoupEntityActionMenuItems } from './SoupEntityActionsMenu';

afterEach(cleanup);

function muteChoice(id: string) {
  return document.querySelector<HTMLElement>(`[data-mute-option="${id}"]`);
}

/** A row's menu with its Mute submenu, whose props the host can replace. */
async function openMuteChoices(first: NotificationMuteMenuProps) {
  const [mute, setMute] = createSignal(first);
  render(() => (
    <ContextMenu>
      <ContextMenuTrigger>
        <span>Row</span>
      </ContextMenuTrigger>
      <ContextMenu.Portal>
        <ContextMenuContent>
          <SoupEntityActionMenuItems
            groups={[
              {
                id: 'notifications',
                items: [
                  {
                    id: 'mute',
                    label: mute().label,
                    onClick: () => {},
                    muteMenu: mute(),
                  },
                ],
              },
            ]}
          />
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  ));
  fireEvent.contextMenu(screen.getByText('Row'));
  const trigger = await screen.findByRole('menuitem', { name: 'Mute' });
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'ArrowRight' });
  const choice = await waitFor(() => {
    const element = muteChoice('mute');
    expect(element).not.toBeNull();
    return element as HTMLElement;
  });
  choice.focus();
  return { choice, setMute };
}

function muteMenu(
  onMute: (muted: boolean) => void,
  extra: Partial<NotificationMuteMenuProps> = {}
): NotificationMuteMenuProps {
  return {
    label: 'Mute',
    unmuteLabel: 'Unmute',
    muted: false,
    onMute,
    onSnooze: () => {},
    ...extra,
  };
}

// If this fails, a refresh of the row while its menu is open takes the
// keyboard from the choice a person is on, and Enter on it does nothing.
it('keeps the focused mute choice when the host passes its props again', async () => {
  const before = vi.fn();
  const after = vi.fn();
  const { choice, setMute } = await openMuteChoices(muteMenu(before));

  setMute(muteMenu(after));

  expect(muteChoice('mute')).toBe(choice);
  expect(document.activeElement).toBe(choice);
  fireEvent.keyDown(choice, { key: 'Enter' });
  expect(after).toHaveBeenCalledWith(true);
  expect(before).not.toHaveBeenCalled();
});

// If this fails, a choice offered or withdrawn above the focused one makes
// Enter run its neighbour.
it('runs the focused choice when Only @mentions comes in above it', async () => {
  const onMute = vi.fn();
  const onChange = vi.fn();
  const { choice, setMute } = await openMuteChoices(muteMenu(onMute));

  setMute(muteMenu(onMute, { mentionsOnly: { active: false, onChange } }));

  expect(muteChoice('mentions-only')).not.toBeNull();
  expect(document.activeElement).toBe(choice);
  fireEvent.keyDown(choice, { key: 'Enter' });
  expect(onMute).toHaveBeenCalledWith(true);
  expect(onChange).not.toHaveBeenCalled();
});

// If this fails, a refresh during a tap on the phone page replaces the
// button under the finger, and the tap lands on nothing.
it('keeps the phone page choice under a tap when its props change', () => {
  const before = vi.fn();
  const after = vi.fn();
  const [mute, setMute] = createSignal(muteMenu(before));
  render(() => <NotificationMuteOptions {...mute()} />);
  const choice = muteChoice('mute');

  setMute(muteMenu(after));

  expect(muteChoice('mute')).toBe(choice);
  choice?.click();
  expect(after).toHaveBeenCalledWith(true);
  expect(before).not.toHaveBeenCalled();
});
