import { ImperativeDialogHost } from '@app/components/ui/components/ImperativeDialog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { staticChannelDirectory } from '@queries/channel/directory';
import { directoryChannel } from '@queries/channel/tests/directory-channel';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import type { ComponentProps, ParentProps } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { promptLabelName } from './ChannelLabelNameDialog';
import { promptSectionChannels } from './next/SectionChannelsDialog';
import { promptSection } from './next/SectionDialog';

const device = vi.hoisted(() => ({ touch: false }));
const previewChannel = vi.hoisted(() => ({
  id: 'first',
  name: 'First',
  channel_type: 'team',
  team_id: 'team',
  is_participant: true,
}));
vi.mock('@queries/channel-labels/channel-labels', () => ({
  useChannelLabelsQuery: () => ({ isPending: false, data: { teamId: 'team' } }),
  useSmartTagPreviewQuery: () => ({
    isPending: false,
    isFetching: false,
    data: { channels: [previewChannel], totalCount: 1 },
  }),
}));

vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));
vi.mock('@ui', async () => ({
  ...(await import('@app/components/ui/components/ImperativeDialog')),
  ...(await import('@app/components/ui/components/Dialog')),
  ...(await import('@app/components/ui/components/Checkbox')),
  ...(await import('@app/components/ui/components/ToggleSwitch')),
  cn: (...values: unknown[]) => values.filter(Boolean).join(' '),
  Layer: (props: ParentProps) => props.children,
  Surface: (props: ParentProps) => <div>{props.children}</div>,
  HoverCard: (props: ParentProps) => <div>{props.children}</div>,
  Tooltip: (props: ParentProps) => <span>{props.children}</span>,
  Input: (props: ComponentProps<'input'>) => <input {...props} />,
  Button: (props: ComponentProps<'button'>) => (
    <button type={props.type} disabled={props.disabled} onClick={props.onClick}>
      {props.children}
    </button>
  ),
}));
const TEAM = { channelType: 'team', teamId: 'team' } as const;
const CHANNELS = [
  directoryChannel('first', { name: 'First', ...TEAM }),
  directoryChannel('second', { name: 'Second', ...TEAM }),
  directoryChannel('existing', { name: 'Existing', ...TEAM }),
  directoryChannel('private', { name: 'Private', channelType: 'private' }),
  directoryChannel('other-team', {
    name: 'Other team',
    channelType: 'team',
    teamId: 'other',
  }),
  directoryChannel('unjoined', {
    name: 'Unjoined',
    ...TEAM,
    isParticipant: false,
  }),
];

function DialogHost() {
  return (
    <ChannelDirectoryProvider
      directory={staticChannelDirectory(() => CHANNELS)}
    >
      <ImperativeDialogHost />
    </ChannelDirectoryProvider>
  );
}

/**
 * The picker's list mounts only the rows on screen; jsdom lays nothing out,
 * so report a 360px list of 36px rows.
 */
function stubListLayout() {
  vi.spyOn(HTMLElement.prototype, 'offsetParent', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.parentElement;
    }
  );
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(
        private readonly report: (entries: ResizeObserverEntry[]) => void
      ) {}
      observe(target: HTMLElement) {
        const height = target.classList.contains('overflow-y-auto') ? 360 : 36;
        this.report([
          {
            target,
            contentRect: { width: 300, height },
            borderBoxSize: [{ inlineSize: 300, blockSize: height }],
            contentBoxSize: [{ inlineSize: 300, blockSize: height }],
          } as unknown as ResizeObserverEntry,
        ]);
      }
      unobserve() {}
      disconnect() {}
    }
  );
}

beforeEach(() => {
  device.touch = false;
  vi.stubGlobal('scrollTo', vi.fn());
  stubListLayout();
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('label naming', () => {
  it('retains the name after failure, prevents duplicate submits, and closes only after saving', async () => {
    render(() => <DialogHost />);
    let finish!: () => void;
    const onConfirm = vi
      .fn()
      .mockRejectedValueOnce(new Error('A label with this name already exists'))
      .mockImplementationOnce(
        () =>
          new Promise<void>((resolve) => {
            finish = resolve;
          })
      );
    const result = promptLabelName({
      title: 'New label',
      body: 'Private',
      confirmLabel: 'Create label',
      onConfirm,
    });
    const input = screen.getByRole('textbox', {
      name: 'Label name',
    }) as HTMLInputElement;
    fireEvent.input(input, { target: { value: '  My group  ' } });
    fireEvent.submit(input.closest('form')!);
    await waitFor(() =>
      expect(screen.getByRole('alert').textContent).toContain('already exists')
    );
    expect(input.value).toBe('  My group  ');
    fireEvent.input(input, { target: { value: 'New name' } });
    fireEvent.submit(input.closest('form')!);
    fireEvent.submit(input.closest('form')!);
    expect(onConfirm).toHaveBeenCalledTimes(2);
    expect(screen.getByRole('dialog', { name: 'New label' })).toBeTruthy();
    finish();
    expect(await result).toBe('New name');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('cancel never saves, and reopening accepts a fresh name', async () => {
    render(() => <DialogHost />);
    const onConfirm = vi.fn(async () => {});
    const props = {
      title: 'New label',
      body: 'Private',
      confirmLabel: 'Create label',
      onConfirm,
    };
    const first = promptLabelName(props);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(await first).toBeUndefined();
    expect(onConfirm).not.toHaveBeenCalled();
    const next = promptLabelName(props);
    const input = screen.getByRole('textbox', {
      name: 'Label name',
    }) as HTMLInputElement;
    expect(input.value).toBe('');
    fireEvent.input(input, { target: { value: 'Second group' } });
    fireEvent.submit(input.closest('form')!);
    expect(await next).toBe('Second group');
    expect(onConfirm).toHaveBeenCalledWith('Second group');
  });
});

describe('section sharing changes', () => {
  it('blocks sharing an existing section with ineligible channels', async () => {
    render(() => <DialogHost />);
    const onConfirm = vi.fn(async () => {});
    const dialog = promptSection({
      scope: 'personal',
      canShare: true,
      initial: {
        id: 'section',
        name: 'Section',
        channelIds: ['private'],
        channelCount: 1,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
      onConfirm,
    });
    const sharing = screen.getByRole('switch', { name: 'Shared with team' });
    expect(sharing).toHaveProperty('disabled', true);
    fireEvent.click(sharing);
    expect(sharing).toHaveProperty('checked', false);
    expect(onConfirm).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await dialog;
  });

  it('keeps an edit open when saving is cancelled and closes after a successful retry', async () => {
    render(() => <DialogHost />);
    const onConfirm = vi
      .fn()
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(undefined);
    const dialog = promptSection({
      scope: 'team',
      canShare: true,
      initial: {
        id: 'section',
        name: 'Section',
        teamId: 'team',
        channelIds: ['first'],
        channelCount: 1,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
      onConfirm,
    });
    fireEvent.click(screen.getByRole('switch', { name: 'Shared with team' }));
    const save = screen.getByRole('button', { name: 'Save section' });
    fireEvent.click(save);
    await waitFor(() => expect(onConfirm).toHaveBeenCalledTimes(1));
    expect(screen.getByRole('dialog', { name: 'Edit section' })).toBeTruthy();
    await waitFor(() => expect(save).toHaveProperty('disabled', false));
    fireEvent.click(save);
    await dialog;
    expect(onConfirm).toHaveBeenLastCalledWith({
      name: 'Section',
      scope: 'personal',
    });
  });
});

describe('section name and rule editing', () => {
  it('keeps rule matches available without hover on touch devices', async () => {
    device.touch = true;
    render(() => <DialogHost />);
    const result = promptSection({
      scope: 'personal',
      canShare: false,
      initial: {
        id: 'section',
        name: 'Section',
        rule: { attribute: 'name', contains: 'First' },
        channelIds: ['first'],
        explicitChannelIds: [],
        channelCount: 1,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
      onConfirm: vi.fn(async () => {}),
    });
    expect(screen.getByRole('list').textContent).toContain('First');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await result;
  });

  it('saves the name and replacement rule together and preserves both after a failure', async () => {
    render(() => <DialogHost />);
    const onConfirm = vi
      .fn()
      .mockRejectedValueOnce(new Error('Save failed'))
      .mockResolvedValueOnce(undefined);
    const result = promptSection({
      scope: 'personal',
      canShare: false,
      initial: {
        id: 'section',
        name: 'Section',
        channelIds: ['first'],
        explicitChannelIds: ['first'],
        channelCount: 1,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
      onConfirm,
    });
    const name = screen.getByRole('textbox', { name: 'Section name' });
    fireEvent.input(name, { target: { value: '  Support  ' } });
    fireEvent.click(screen.getByRole('switch', { name: 'Match by name' }));
    const save = screen.getByRole('button', { name: 'Replace channel list' });
    expect(save).toHaveProperty('disabled', true);
    const pattern = screen.getByRole('textbox', { name: 'Name contains' });
    fireEvent.input(pattern, { target: { value: '  support  ' } });
    fireEvent.click(save);
    await waitFor(() =>
      expect(screen.getByRole('alert').textContent).toContain('Save failed')
    );
    expect(name).toHaveProperty('value', '  Support  ');
    expect(pattern).toHaveProperty('value', '  support  ');
    fireEvent.click(save);
    await result;
    expect(onConfirm).toHaveBeenCalledTimes(2);
    expect(onConfirm).toHaveBeenLastCalledWith({
      name: 'Support',
      scope: 'personal',
      rule: { attribute: 'name', contains: 'support' },
    });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('does not replace manual picks when matching is turned off before saving', async () => {
    render(() => <DialogHost />);
    const onConfirm = vi.fn(async () => {});
    const result = promptSection({
      scope: 'personal',
      canShare: false,
      initial: {
        id: 'section',
        name: 'Section',
        channelIds: ['first'],
        explicitChannelIds: ['first'],
        channelCount: 1,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
      onConfirm,
    });
    const match = screen.getByRole('switch', { name: 'Match by name' });
    fireEvent.click(match);
    fireEvent.input(screen.getByRole('textbox', { name: 'Name contains' }), {
      target: { value: 'support' },
    });
    fireEvent.click(match);
    fireEvent.input(screen.getByRole('textbox', { name: 'Section name' }), {
      target: { value: 'Renamed' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save section' }));
    await result;
    expect(onConfirm).toHaveBeenCalledExactlyOnceWith({
      name: 'Renamed',
      scope: 'personal',
    });
  });
});

describe('section channel selection', () => {
  it('offers only eligible additions and retries failed channels without replaying successful additions', async () => {
    render(() => <DialogHost />);
    const onConfirm = vi
      .fn()
      .mockResolvedValueOnce(['second'])
      .mockResolvedValueOnce([]);
    const result = promptSectionChannels({
      label: {
        id: 'section',
        name: 'Section',
        teamId: 'team',
        channelIds: ['existing'],
        channelCount: 1,
        sortOrder: 0,
        createdAt: '2026-01-01',
        updatedAt: '2026-01-01',
      },
      onConfirm,
    });
    expect(screen.getAllByRole('checkbox')).toHaveLength(2);
    fireEvent.click(screen.getByRole('checkbox', { name: 'First' }));
    fireEvent.click(screen.getByRole('checkbox', { name: 'Second' }));
    fireEvent.click(screen.getByRole('button', { name: 'Add 2 channels' }));
    await waitFor(() => expect(screen.getByRole('alert')).toBeTruthy());
    expect(onConfirm).toHaveBeenLastCalledWith(['first', 'second']);
    expect(screen.queryByRole('checkbox', { name: 'First' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Add 1 channel' }));
    await result;
    expect(onConfirm).toHaveBeenLastCalledWith(['second']);
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
