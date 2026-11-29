import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { RoutineTriggerDraft } from '../core/routine-triggers';
import { RoutineTriggers } from './routine-triggers';

const phone = vi.hoisted(() => ({ value: false }));

vi.mock('@core/component/DatePicker/DatePickerUI', () => ({
  DatePickerUI: () => null,
}));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => phone.value }));

const email: RoutineTriggerDraft = {
  id: 'email',
  kind: 'event',
  events: ['email.message_received'],
  condition: 'Is this about money?',
};

const TEAM_INBOX = '01900000-0000-7000-8000-0000000000a1';

function renderRows(
  initial: RoutineTriggerDraft[],
  offer: { offerEvents?: boolean; offerWebhooks?: boolean } = {}
) {
  const [triggers, setTriggers] = createSignal(initial);
  const onChange = vi.fn(setTriggers);
  const slots = {
    renderInboxPicker: (
      inboxes: () => string[],
      change: (inboxes: string[]) => void
    ) => (
      <label>
        team@example.com
        <input
          type="checkbox"
          checked={inboxes().includes(TEAM_INBOX)}
          onChange={(event) =>
            change(event.currentTarget.checked ? [TEAM_INBOX] : [])
          }
        />
      </label>
    ),
    renderInboxesLabel: (inboxes: string[]) => <>{inboxes.length} picked</>,
    renderEventLabel: () => <>Your inbox</>,
    renderEventScope: () => null,
    renderEventCondition: (
      trigger: () => Extract<RoutineTriggerDraft, { kind: 'event' }>,
      change: (condition: string | undefined) => void
    ) => (
      <label>
        Only run if AI says yes
        <textarea
          value={trigger().condition ?? ''}
          onInput={(event) => change(event.currentTarget.value)}
        />
      </label>
    ),
  };
  // As on the routine's page: the card, then Add trigger in the tray below.
  render(() => (
    <>
      <RoutineTriggers
        layout="rows"
        triggers={triggers()}
        onChange={onChange}
        {...slots}
      />
      <RoutineTriggers
        layout="add"
        triggers={triggers()}
        onChange={onChange}
        {...slots}
        {...offer}
      />
    </>
  ));
  return { triggers, onChange };
}

/** Kobalte menus open from the keyboard in jsdom. */
function press(element: HTMLElement, key: string) {
  element.focus();
  fireEvent.keyDown(element, { key });
}

function openAddTrigger() {
  press(screen.getByRole('button', { name: 'Add trigger' }), 'Enter');
  return screen.getByRole('textbox', { name: 'Search triggers' });
}

function item(name: RegExp | string) {
  return screen.getByRole('menuitem', { name, hidden: true });
}

beforeEach(() => {
  phone.value = false;
  // A phone's sheet measures itself.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

describe('routine triggers on the routine page', () => {
  it('reads each trigger as a sentence with its AI check hanging below', () => {
    const { triggers } = renderRows([email]);
    expect(
      screen.getByRole('button', { name: 'Change New email received trigger' })
    ).toBeTruthy();
    expect(screen.getByText('in')).toBeTruthy();
    expect(screen.getByText('Is this about money?')).toBeTruthy();
    fireEvent.click(
      screen.getByRole('button', {
        name: 'Edit condition: Is this about money?',
      })
    );
    const panel = screen.getByRole('dialog', { name: 'Edit condition' });
    fireEvent.input(within(panel).getByRole('textbox'), {
      target: { value: 'Is this an invoice?' },
    });
    fireEvent.click(within(panel).getByRole('button', { name: 'Done' }));
    expect(triggers()).toMatchObject([{ condition: 'Is this an invoice?' }]);
    // × takes the check away; + Filter adds one back, once it is picked
    // among the filters an email trigger can take.
    fireEvent.click(screen.getByRole('button', { name: 'Remove condition' }));
    expect(triggers()[0]).toMatchObject({ condition: undefined });
    press(screen.getByRole('button', { name: 'Add filter' }), 'Enter');
    press(item(/^AI check/), 'Enter');
    const filter = screen.getByRole('dialog', { name: 'Add filter' });
    fireEvent.input(within(filter).getByRole('textbox'), {
      target: { value: 'Is it urgent?' },
    });
    fireEvent.click(within(filter).getByRole('button', { name: 'Done' }));
    expect(triggers()).toMatchObject([{ condition: 'Is it urgent?' }]);
  });

  it('narrows an email trigger to some inboxes from + Filter', () => {
    const { triggers } = renderRows([{ ...email, condition: undefined }]);
    press(screen.getByRole('button', { name: 'Add filter' }), 'Enter');
    press(item(/^Inbox/), 'Enter');
    const editor = screen.getByRole('dialog', { name: 'Add filter' });
    fireEvent.click(
      within(editor).getByRole('checkbox', { name: 'team@example.com' })
    );
    fireEvent.click(within(editor).getByRole('button', { name: 'Done' }));
    expect(triggers()).toMatchObject([{ inboxes: [TEAM_INBOX] }]);
    expect(screen.getByText('1 picked')).toBeTruthy();

    // Only the AI check is left to add, so + Filter opens it straight away.
    fireEvent.click(screen.getByRole('button', { name: 'Add filter' }));
    expect(
      within(screen.getByRole('dialog', { name: 'Add filter' })).getByRole(
        'textbox'
      )
    ).toBeTruthy();

    // × watches every inbox again.
    fireEvent.click(screen.getByRole('button', { name: 'Watch every inbox' }));
    expect(triggers()[0]).toMatchObject({ inboxes: undefined });
  });

  it('drops picked inboxes when an email trigger becomes another event', () => {
    const { triggers } = renderRows([{ ...email, inboxes: [TEAM_INBOX] }]);
    press(
      screen.getByRole('button', { name: 'Change New email received trigger' }),
      'Enter'
    );
    press(item('Tasks'), 'ArrowRight');
    press(item(/^Task created/), 'Enter');
    expect(triggers()[0]).toMatchObject({
      events: ['task.created'],
      inboxes: undefined,
    });
  });

  it('adds a trigger from its type’s submenu', () => {
    const { triggers } = renderRows([]);
    openAddTrigger();
    press(item('Tasks'), 'ArrowRight');
    press(item(/^Task created/), 'Enter');
    const panel = screen.getByRole('dialog', { name: 'Add trigger' });
    expect(within(panel).getByText('Task created')).toBeTruthy();
    fireEvent.click(within(panel).getByRole('button', { name: 'Add trigger' }));
    expect(triggers()).toMatchObject([
      { kind: 'event', events: ['task.created'] },
    ]);
  });

  it('adds a webhook trigger, which watches no items', () => {
    const { triggers } = renderRows([]);
    openAddTrigger();
    press(item('Webhooks'), 'ArrowRight');
    press(item(/^Webhook received/), 'Enter');
    const panel = screen.getByRole('dialog', { name: 'Add trigger' });
    expect(
      within(panel).getByText(/POSTs text, such as JSON, to this routine’s URL/)
    ).toBeTruthy();
    fireEvent.click(within(panel).getByRole('button', { name: 'Add trigger' }));
    expect(triggers()).toEqual([
      expect.objectContaining({ kind: 'event', events: ['webhook'] }),
    ]);
    expect(triggers()[0]).toMatchObject({ ids: undefined });
    expect(
      screen.getByRole('button', { name: 'Change Webhook received trigger' })
    ).toBeTruthy();
    expect(screen.queryByText('in')).toBeNull();
  });

  it('offers webhooks under their own flag, even without activity triggers', () => {
    renderRows([], { offerEvents: false });
    openAddTrigger();
    expect(item('Webhooks')).toBeTruthy();
    expect(
      screen.queryByRole('menuitem', { name: 'Email', hidden: true })
    ).toBeNull();
  });

  it('hides webhooks when their flag is off', () => {
    renderRows([], { offerWebhooks: false });
    openAddTrigger();
    expect(item('Email')).toBeTruthy();
    expect(
      screen.queryByRole('menuitem', { name: 'Webhooks', hidden: true })
    ).toBeNull();
  });

  it('switches a trigger’s event from its token, keeping its AI check', () => {
    const { triggers } = renderRows([email]);
    press(
      screen.getByRole('button', { name: 'Change New email received trigger' }),
      'Enter'
    );
    press(item('Tasks'), 'ArrowRight');
    press(item(/^Task created/), 'Enter');
    expect(triggers()).toMatchObject([
      {
        id: 'email',
        events: ['task.created'],
        condition: 'Is this about money?',
      },
    ]);
  });

  it('keeps a GitHub trigger’s repositories and added tests across presets', () => {
    const merged: RoutineTriggerDraft = {
      id: 'merged',
      kind: 'event',
      events: ['github'],
      github: {
        events: ['pull_request'],
        actions: ['closed'],
        repositories: ['acme/app'],
        includeBots: true,
      },
      match: [
        { path: 'pull_request.merged', op: 'equals', value: 'true' },
        { path: 'pull_request.base.ref', op: 'equals', value: 'main' },
      ],
    };
    const { triggers, onChange } = renderRows([merged]);
    const token = () =>
      screen.getByRole('button', {
        name: /^Change Pull request (merged|opened) trigger$/,
      });
    // Choosing the event it already has changes nothing.
    press(token(), 'Enter');
    press(item('GitHub'), 'ArrowRight');
    press(item(/^Pull request merged/), 'Enter');
    expect(onChange).not.toHaveBeenCalled();
    press(token(), 'Enter');
    press(item('GitHub'), 'ArrowRight');
    press(item(/^Pull request opened/), 'Enter');
    expect(triggers()).toMatchObject([
      {
        events: ['github'],
        github: {
          events: ['pull_request'],
          actions: ['opened'],
          repositories: ['acme/app'],
          includeBots: true,
        },
        // The merged preset's own test goes; the one added on top stays.
        match: [{ path: 'pull_request.base.ref', op: 'equals', value: 'main' }],
      },
    ]);
  });

  it('drops a GitHub preset’s own test when the new preset has none', () => {
    const merged: RoutineTriggerDraft = {
      id: 'merged',
      kind: 'event',
      events: ['github'],
      github: {
        events: ['pull_request'],
        actions: ['closed'],
        repositories: [],
        includeBots: false,
      },
      match: [{ path: 'pull_request.merged', op: 'equals', value: 'true' }],
    };
    const { triggers } = renderRows([merged]);
    press(
      screen.getByRole('button', {
        name: 'Change Pull request merged trigger',
      }),
      'Enter'
    );
    press(item('GitHub'), 'ArrowRight');
    press(item(/^Pull request opened/), 'Enter');
    // "Opened" must not keep matching only merged pull requests.
    expect(triggers()[0]).not.toHaveProperty('match.0');
    expect(triggers()).toMatchObject([
      { github: { events: ['pull_request'], actions: ['opened'] } },
    ]);
  });

  it('searches every submenu, and a typed schedule becomes the top row', () => {
    const { triggers } = renderRows([]);
    const search = openAddTrigger();
    fireEvent.input(search, { target: { value: 'status' } });
    expect(item(/^Status changed/).textContent).toContain('Tasks');
    fireEvent.input(search, { target: { value: 'every weekday at 9am' } });
    const [first] = screen.getAllByRole('menuitem', { hidden: true });
    expect(first?.textContent).toContain('Weekdays at 9:00 AM');
    fireEvent.keyDown(search, { key: 'Enter' });
    const panel = screen.getByRole('dialog', { name: 'Add trigger' });
    expect(
      within(panel).getByRole<HTMLInputElement>('textbox', { name: 'Run time' })
        .value
    ).toBe('9:00 AM');
    fireEvent.click(within(panel).getByRole('button', { name: 'Add trigger' }));
    expect(triggers()).toMatchObject([
      { kind: 'schedule', frequency: 'week', time: '09:00' },
    ]);
  });

  it('leaves Enter to an input method that is composing', async () => {
    renderRows([]);
    const search = openAddTrigger();
    fireEvent.input(search, { target: { value: 'task' } });
    fireEvent.keyDown(search, { key: 'Enter', isComposing: true });
    // Still searching: confirming a candidate picked nothing.
    expect(screen.getByRole('textbox', { name: 'Search triggers' })).toBe(
      search
    );
    // A plain Enter picks the first match and leaves the search.
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(screen.getByRole('dialog', { name: 'Add trigger' })).toBeTruthy();
    // The menu closed (jsdom keeps its exit animation's content around).
    const [menuButton] = screen.getAllByRole('button', {
      name: 'Add trigger',
      hidden: true,
    });
    await waitFor(() =>
      expect(menuButton?.getAttribute('aria-expanded')).toBe('false')
    );
  });

  it('opens a type in place on a phone, with a row back', () => {
    phone.value = true;
    renderRows([]);
    openAddTrigger();
    press(item('Tasks'), 'Enter');
    expect(item(/^Status changed/)).toBeTruthy();
    expect(
      screen.queryByRole('menuitem', { name: 'Email', hidden: true })
    ).toBeNull();
    press(item('Tasks'), 'Enter');
    expect(item('Email')).toBeTruthy();
  });

  it('edits a chosen trigger in a sheet on a phone', async () => {
    phone.value = true;
    renderRows([]);
    openAddTrigger();
    press(item('Tasks'), 'Enter');
    press(item(/^Task created/), 'Enter');
    const sheet = await screen.findByRole('dialog', { name: 'Add trigger' });
    expect(
      within(sheet).getByRole('button', { name: 'Add trigger' })
    ).toBeTruthy();
  });
});
