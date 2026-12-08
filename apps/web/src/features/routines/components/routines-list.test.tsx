import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { featuredTemplates } from '../core/routine-templates';
import type { RoutineRow } from '../core/types';
import { TEST_CATALOG } from '../tests/catalog';
import type { RoutineRowMenuActions } from './routine-row-menu';
import { type RoutinesDiscover, RoutinesList } from './routines-list';

vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));

vi.stubGlobal(
  'ResizeObserver',
  class {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
);

const device = vi.hoisted(() => ({ touch: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));

afterEach(() => {
  cleanup();
  device.touch = false;
});
const rows: RoutineRow[] = [
  {
    id: 'mine',
    name: 'Morning briefing',
    createdAt: '',
    when: 'Weekdays at 9:00 AM',
    whenKind: 'schedule',
    does: 'Sum up my day',
    ai: 'Ask AI',
    group: 'schedule',
    lastRun: { at: '9:00 AM', outcome: 'succeeded', summary: 'Asked AI' },
    status: 'Active',
    enabled: true,
    editable: true,
    children: [],
    pausedByParent: false,
  },
  {
    id: 'revenue',
    name: 'Revenue signals',
    createdAt: '',
    when: 'New email received',
    whenKind: 'email',
    does: 'Label invoices · Archive newsletters',
    ai: 'Ask AI',
    group: 'activity',
    lastRun: {
      at: 'Monday',
      outcome: 'failed',
      summary: 'Failed: No label named "Receipts" in this thread\'s inbox.',
    },
    status: 'Paused',
    enabled: false,
    editable: true,
    children: [],
    pausedByParent: false,
  },
];
function setup(overrides: Partial<Parameters<typeof RoutinesList>[0]> = {}) {
  const props = {
    rows,
    loading: false,
    error: false,
    onCreate: vi.fn(),
    onOpen: vi.fn(),
    onToggle: vi.fn(),
    onRetry: vi.fn(),
    ...overrides,
  };
  render(() => <RoutinesList {...props} />);
  return props;
}
describe('routines list', () => {
  it('filters routines and agents without losing navigation', () => {
    const props = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Search routines' }));
    fireEvent.input(screen.getByRole('searchbox'), {
      target: { value: 'invoice' },
    });
    expect(screen.queryByText('Morning briefing')).toBeNull();
    fireEvent.click(
      screen.getByRole('button', {
        name: 'Revenue signals',
      })
    );
    expect(props.onOpen).toHaveBeenCalledWith('revenue');
    expect(props.onOpen).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole('button', { name: 'Close search' }));
    fireEvent.click(screen.getByRole('button', { name: 'Morning briefing' }));
    expect(props.onOpen).toHaveBeenLastCalledWith('mine');
    expect(screen.queryByRole('button', { name: /^Team$/ })).toBeNull();
    expect(
      screen.queryByRole('group', { name: 'Routine ownership' })
    ).toBeNull();
  });
  it('finds a later trigger even when the row shows only the first', () => {
    const props = setup({
      rows: [
        {
          ...rows[0]!,
          when: 'Weekdays at 9:00 AM +1',
          whenDetails: 'Weekdays at 9:00 AM\nNew task created',
        },
      ],
    });
    fireEvent.click(screen.getByRole('button', { name: 'Search routines' }));
    fireEvent.input(screen.getByRole('searchbox'), {
      target: { value: 'New task created' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Morning briefing' }));
    expect(props.onOpen).toHaveBeenCalledWith('mine');
  });
  it('toggles the enabled property without opening the routine', () => {
    const props = setup();
    const on = screen.getByRole('switch', {
      name: 'Enabled for Morning briefing',
    }) as HTMLInputElement;
    expect(on.checked).toBe(true);
    fireEvent.click(on);
    expect(props.onToggle).toHaveBeenCalledWith(rows[0]);
    const off = screen.getByRole('switch', {
      name: 'Enabled for Revenue signals',
    }) as HTMLInputElement;
    expect(off.checked).toBe(false);
    fireEvent.click(off);
    expect(props.onToggle).toHaveBeenLastCalledWith(rows[1]);
    expect(props.onOpen).not.toHaveBeenCalled();
  });
  it('prevents repeated changes while a property is saving', () => {
    const props = setup({ pendingId: 'mine' });
    const toggle = screen.getByRole('switch', {
      name: 'Enabled for Morning briefing',
    }) as HTMLInputElement;
    expect(toggle.disabled).toBe(true);
    fireEvent.click(toggle);
    expect(props.onToggle).not.toHaveBeenCalled();
    expect(props.onOpen).not.toHaveBeenCalled();
  });
  it('opens and toggles routines from their cards on touch', () => {
    device.touch = true;
    const props = setup();
    const scheduled = within(
      screen.getByRole('region', { name: 'On a schedule' })
    );
    fireEvent.click(
      scheduled.getByRole('switch', { name: 'Enabled for Morning briefing' })
    );
    expect(props.onToggle).toHaveBeenCalledWith(rows[0]);
    expect(props.onOpen).not.toHaveBeenCalled();
    const activity = within(
      screen.getByRole('region', { name: 'When something happens' })
    );
    fireEvent.click(activity.getByRole('button', { name: 'Revenue signals' }));
    expect(props.onOpen).toHaveBeenCalledWith('revenue');
  });
  it('filters your routines to those that are on and clears the filter', () => {
    setup();
    const filter = screen.getByRole('switch', {
      name: 'On only',
      checked: false,
    });
    fireEvent.click(filter);
    expect(
      screen.getByRole('button', { name: 'Morning briefing' })
    ).toBeTruthy();
    expect(
      screen.queryByRole('button', { name: 'Revenue signals' })
    ).toBeNull();
    expect(screen.getByRole('switch', { name: 'On only', checked: true })).toBe(
      filter
    );
    fireEvent.click(filter);
    expect(
      screen.getByRole('button', { name: 'Revenue signals' })
    ).toBeTruthy();
  });
  it('starts a routine from a template card above the list', () => {
    const onTemplate = vi.fn();
    const props = setup({
      templates: featuredTemplates(TEST_CATALOG, true),
      onTemplate,
    });
    const strip = within(screen.getByRole('region', { name: 'Templates' }));
    expect(
      strip
        .getAllByRole('button', { name: /^Start a routine from/ })
        .map((card) => card.getAttribute('aria-label'))
    ).toEqual([
      'Start a routine from Sort my inbox',
      'Start a routine from Triage new tasks',
      'Start a routine from Morning brief',
      'Start a routine from Share updates',
    ]);
    // Each card says what starts it and what it does.
    expect(strip.getByText('New email received')).toBeTruthy();
    expect(strip.getByText('Label with AI')).toBeTruthy();
    fireEvent.click(
      strip.getByRole('button', { name: 'Start a routine from Morning brief' })
    );
    expect(onTemplate).toHaveBeenCalledWith(
      expect.objectContaining({ key: 'brief' })
    );
    fireEvent.click(strip.getByRole('button', { name: 'All templates' }));
    expect(props.onCreate).toHaveBeenCalledOnce();
    // A search is about routines; the templates step aside.
    fireEvent.click(screen.getByRole('button', { name: 'Search routines' }));
    fireEvent.input(screen.getByRole('searchbox'), {
      target: { value: 'invoice' },
    });
    expect(screen.queryByRole('region', { name: 'Templates' })).toBeNull();
  });

  it('keeps a draft being written while a search or Discover hides it', () => {
    setup({
      composer: <input aria-label="Describe a routine" />,
      discover: {
        row: () => null,
        page: () => <p>Discover page</p>,
        unseen: () => false,
      },
    });
    const field = screen.getByRole('textbox', {
      name: 'Describe a routine',
    }) as HTMLInputElement;
    fireEvent.input(field, { target: { value: 'Sum up my inbox' } });
    fireEvent.click(screen.getByRole('button', { name: 'Search routines' }));
    fireEvent.input(screen.getByRole('searchbox'), {
      target: { value: 'invoice' },
    });
    expect(
      screen.queryByRole('textbox', { name: 'Describe a routine' })
    ).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Close search' }));
    fireEvent.click(screen.getByRole('radio', { name: 'Discover' }));
    expect(
      screen.queryByRole('textbox', { name: 'Describe a routine' })
    ).toBeNull();
    fireEvent.click(screen.getByRole('radio', { name: /^All/ }));
    expect(screen.getByRole('textbox', { name: 'Describe a routine' })).toBe(
      field
    );
    expect(field.value).toBe('Sum up my inbox');
  });

  it('opens a blank routine without a templates section', () => {
    const props = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Create routine' }));
    expect(props.onCreate).toHaveBeenCalledOnce();
    expect(screen.queryByText(/templates/i)).toBeNull();
  });

  describe('with suggestions', () => {
    function withDiscover(unseen = true) {
      const discover: RoutinesDiscover = {
        row: (openDiscover) => (
          <section aria-label="Suggested for you">
            <button type="button" onClick={openDiscover}>
              10 more
            </button>
          </section>
        ),
        page: (search) => <p>Discover page, search “{search()}”</p>,
        unseen: () => unseen,
      };
      return setup({
        discover,
        templates: featuredTemplates(TEST_CATALOG, true),
        onTemplate: vi.fn(),
      });
    }

    it('shows one row of them above the list instead of the templates', () => {
      withDiscover();
      expect(
        screen.getByRole('region', { name: 'Suggested for you' })
      ).toBeTruthy();
      expect(screen.queryByRole('region', { name: 'Templates' })).toBeNull();
      expect(screen.getByRole('region', { name: 'Routines' })).toBeTruthy();
      // The status filter only applies to saved routines.
      fireEvent.click(screen.getByRole('switch', { name: 'On only' }));
      expect(
        screen.queryByRole('region', { name: 'Suggested for you' })
      ).toBeTruthy();
    });

    it('opens Discover from its tab or the row, in place of the list', () => {
      withDiscover();
      fireEvent.click(screen.getByRole('button', { name: '10 more' }));
      expect(
        screen.getByRole('radio', { name: 'Discover', checked: true })
      ).toBeTruthy();
      expect(screen.getByText('Discover page, search “”')).toBeTruthy();
      expect(screen.queryByRole('region', { name: 'Routines' })).toBeNull();
      // The list's search narrows Discover too.
      fireEvent.click(screen.getByRole('button', { name: 'Search routines' }));
      fireEvent.input(screen.getByRole('searchbox'), {
        target: { value: 'inbox' },
      });
      expect(screen.getByText('Discover page, search “inbox”')).toBeTruthy();
      fireEvent.click(screen.getByRole('radio', { name: /^All/ }));
      expect(screen.getByRole('region', { name: 'Routines' })).toBeTruthy();
    });

    it('keeps the templates where suggestions are off', () => {
      setup({
        templates: featuredTemplates(TEST_CATALOG, true),
        onTemplate: vi.fn(),
      });
      expect(screen.getByRole('region', { name: 'Templates' })).toBeTruthy();
      expect(screen.queryByRole('radio', { name: 'Discover' })).toBeNull();
    });
  });

  describe('as cards', () => {
    const card = (name: string) =>
      screen.getByRole('button', { name }).closest('li') as HTMLElement;

    it('lays routines out in a section per kind of trigger, each compact card saying how it last ran', () => {
      setup();
      expect(screen.queryByRole('table')).toBeNull();
      const routines = within(
        screen.getByRole('region', { name: 'Your routines' })
      );
      expect(
        routines
          .getAllByRole('heading', { level: 3 })
          .map((heading) => heading.textContent)
      ).toEqual(['When something happens', 'On a schedule']);
      expect(card('Morning briefing').textContent).toContain(
        'Weekdays at 9:00 AMRan 9:00 AM'
      );
      // A compact card: its name and one line on its state, no description.
      expect(card('Morning briefing').textContent).not.toContain(
        'Sum up my day'
      );
      expect(card('Revenue signals').textContent).toContain(
        'New email receivedOff'
      );
    });

    it('shows a failed run in one line, and opens the routine from its card', () => {
      const props = setup({
        rows: [{ ...rows[1]!, enabled: true, status: 'Active' }],
      });
      expect(card('Revenue signals').textContent).toContain('Failed Monday');
      fireEvent.click(screen.getByRole('button', { name: 'Revenue signals' }));
      expect(props.onOpen).toHaveBeenCalledWith('revenue');
    });

    it('stops a run in progress from its card', () => {
      const onStop = vi.fn();
      const running = { ...rows[0]!, status: 'Running' as const };
      setup({ rows: [running], menu: menuActions({ onStop }) });
      expect(card('Morning briefing').textContent).toContain('Running now');
      fireEvent.click(
        screen.getByRole('button', { name: 'Stop the run of Morning briefing' })
      );
      expect(onStop).toHaveBeenCalledWith(running);
    });

    it('offers Stop only to the routine’s owner', () => {
      const running = {
        ...rows[0]!,
        status: 'Running' as const,
        editable: false,
      };
      setup({ rows: [running], menu: menuActions() });
      expect(card('Morning briefing').textContent).toContain('Running now');
      expect(
        screen.queryByRole('button', {
          name: 'Stop the run of Morning briefing',
        })
      ).toBeNull();
    });

    it('says it is stopping until the run ends', () => {
      const running = { ...rows[0]!, status: 'Running' as const };
      setup({
        rows: [running],
        menu: menuActions({ stopPending: () => true }),
      });
      expect(card('Morning briefing').textContent).toContain('Stopping…');
      expect(
        (
          screen.getByRole('button', {
            name: 'Stop the run of Morning briefing',
          }) as HTMLButtonElement
        ).disabled
      ).toBe(true);
    });

    it('counts what a routine’s runs created', () => {
      setup({ rows: [{ ...rows[0]!, children: [{ ...rows[1]! }] }] });
      expect(card('Morning briefing').textContent).toContain('1 sub-routine');
    });

    it('starts someone with no routines from a new one or Discover', () => {
      const discover: RoutinesDiscover = {
        row: (open) => (
          <button type="button" onClick={open}>
            suggestions
          </button>
        ),
        page: () => <p>Discover page</p>,
        unseen: () => false,
      };
      const props = setup({ rows: [], discover });
      expect(
        screen.getByRole('heading', { name: 'Nothing is running yet' })
      ).toBeTruthy();
      fireEvent.click(screen.getByRole('button', { name: 'New routine' }));
      expect(props.onCreate).toHaveBeenCalledOnce();
      fireEvent.click(screen.getByRole('button', { name: 'Browse Discover' }));
      expect(screen.getByText('Discover page')).toBeTruthy();
    });
  });

  it('shows what each routine spent on AI lately on its card, on desktop and touch', () => {
    const usage = (id: string) => (id === 'mine' ? '6.4% · 30d' : undefined);
    setup({ usage });
    expect(screen.getByText('6.4% · 30d')).toBeTruthy();
    cleanup();
    device.touch = true;
    setup({ usage });
    const card = screen.getByText('Morning briefing').closest('li');
    expect(
      card && within(card as HTMLElement).getByText('6.4% · 30d')
    ).toBeTruthy();
  });

  it('shows no usage where none is given', () => {
    setup();
    expect(screen.queryByText(/· 30d/)).toBeNull();
  });
});

function menuActions(
  overrides: Partial<RoutineRowMenuActions> = {}
): RoutineRowMenuActions {
  return {
    onOpenInNewSplit: vi.fn(),
    canOpenInNewSplit: () => true,
    onOpenInNewTab: vi.fn(),
    onRun: vi.fn(),
    runPending: () => false,
    onStop: vi.fn(),
    stopPending: () => false,
    onDuplicate: vi.fn(),
    onKeep: vi.fn(),
    onCopyLink: vi.fn(),
    onCopyId: vi.fn(),
    onShare: vi.fn(),
    onDelete: vi.fn(),
    entity: (row) => ({
      id: row.id,
      type: 'routine',
      name: row.name,
      ownerId: 'me',
      status: { kind: 'unscheduled' },
    }),
    ...overrides,
  };
}
