import { publishSessionActivity } from '@core/agent-session/session-activity';
import type { AgentSessionEntity } from '@entity';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { AgentConversationEntity } from '../../core/recent-conversations';
import {
  buildAgentRoster,
  type PersistedAgentLike,
  type RuntimeLike,
} from '../../core/roster';
import {
  PersonifiedAgentsSection,
  type PersonifiedAgentsSectionProps,
} from './personified-agents-section';

const unread = vi.hoisted(() => {
  const ids: string[] = [];
  return { ids };
});
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@solid-primitives/resize-observer', () => ({
  createResizeObserver: () => {},
}));
vi.mock('@entity/utils/filter', () => ({
  unreadFilterFn: (entity: { id: string }) => unread.ids.includes(entity.id),
}));

function saved(
  id: string,
  name: string,
  overrides: Partial<PersistedAgentLike> = {}
): PersistedAgentLike {
  return {
    bot: {
      id,
      name,
      handle: id,
      owner: { type: 'user', user_id: 'macro|me@example.com' },
    },
    harness: 'in-memory',
    default_model: 'model',
    ...overrides,
  };
}

function rosterOf(agents: PersistedAgentLike[], runtimes: RuntimeLike[] = []) {
  return buildAgentRoster({
    agents,
    runtimes,
    cursorConnected: true,
    cursorNeedsConnection: false,
  });
}

function session(
  id: string,
  botId: string,
  overrides: Partial<AgentSessionEntity> = {}
): AgentConversationEntity {
  return {
    type: 'agent_session',
    id,
    name: `Title of ${id}`,
    ownerId: 'me',
    botId,
    status: 'acp_ready',
    turnState: 'complete',
    updatedAt: '2026-11-01T10:00:00Z',
    ...overrides,
  };
}

function renderSection(overrides: Partial<PersonifiedAgentsSectionProps>) {
  const onOpenAgent = vi.fn();
  const onCreateAgent = vi.fn();
  const view = render(() => (
    <PersonifiedAgentsSection
      roster={rosterOf([])}
      loading={false}
      availabilityLoading={false}
      error={false}
      conversations={[]}
      search=""
      onOpenAgent={onOpenAgent}
      onCreateAgent={onCreateAgent}
      {...overrides}
    />
  ));
  const row = (id: string) =>
    view.container.querySelector<HTMLElement>(
      `[data-personified-agent="${id}"]`
    );
  return { ...view, row, onOpenAgent, onCreateAgent };
}

afterEach(() => {
  cleanup();
  unread.ids = [];
  publishSessionActivity('running', null);
});

describe('PersonifiedAgentsSection', () => {
  it('sums the conversations of each agent into a badge and a line', () => {
    unread.ids = ['read-me'];
    publishSessionActivity('running', 'Searching your workspace');
    const { row } = renderSection({
      roster: rosterOf([
        saved('scout', 'Scout'),
        saved('writer', 'Writer'),
        saved('reader', 'Reader'),
        saved('asker', 'Asker'),
        saved('quiet', 'Quiet'),
      ]),
      conversations: [
        session('old', 'scout', { updatedAt: '2026-11-01T09:00:00Z' }),
        session('running', 'scout', {
          turnState: 'running',
          updatedAt: '2026-11-01T11:00:00Z',
        }),
        session('done', 'writer'),
        session('read-me', 'reader'),
        session('blocked', 'asker', { turnState: 'blocked' }),
      ],
    });

    expect(row('scout')?.dataset.presence).toBe('working');
    expect(row('scout')?.textContent).toContain('Searching your workspace');
    expect(row('writer')?.dataset.presence).toBe('idle');
    expect(row('writer')?.textContent).toContain('Title of done');
    expect(row('reader')?.dataset.presence).toBe('unread');
    expect(row('asker')?.dataset.presence).toBe('waiting');
    expect(row('quiet')?.dataset.presence).toBe('idle');
    expect(row('quiet')?.textContent).toContain('No conversations yet');
  });

  it('opens the agent that was clicked', () => {
    const { onOpenAgent } = renderSection({
      roster: rosterOf([saved('scout', 'Scout'), saved('quiet', 'Quiet')]),
      conversations: [session('older', 'scout')],
    });

    fireEvent.click(screen.getByRole('button', { name: 'Quiet' }));
    expect(onOpenAgent).toHaveBeenCalledTimes(1);
    expect(onOpenAgent.mock.calls[0][0].id).toBe('quiet');
  });

  it('reads status, line and selection from an agent’s direct message', () => {
    const { row } = renderSection({
      roster: rosterOf([saved('scout', 'Scout'), saved('writer', 'Writer')]),
      conversations: [
        session('old', 'scout', { updatedAt: '2026-11-01T09:00:00Z' }),
      ],
      dms: [
        {
          botId: 'scout',
          channelId: 'scout-dm',
          working: false,
          latest: {
            text: 'Here is the summary.',
            at: Date.parse('2026-11-05T09:00:00Z'),
            fromAgent: true,
          },
        },
        { botId: 'writer', channelId: 'writer-dm', working: true },
      ],
      activeDmChannelId: 'writer-dm',
    });

    expect(row('scout')?.textContent).toContain('Here is the summary.');
    expect(row('writer')?.dataset.presence).toBe('working');
    expect(row('writer')?.textContent).toContain('Working');
    expect(
      screen
        .getByRole('button', { name: 'Writer' })
        .getAttribute('aria-current')
    ).toBe('page');
    expect(
      screen.getByRole('button', { name: 'Scout' }).getAttribute('aria-current')
    ).toBeNull();
  });

  it('marks the agent whose conversation is open', () => {
    renderSection({
      roster: rosterOf([saved('scout', 'Scout'), saved('quiet', 'Quiet')]),
      conversations: [session('open', 'scout')],
      activeConversationId: 'open',
    });

    expect(
      screen.getByRole('button', { name: 'Scout' }).getAttribute('aria-current')
    ).toBe('page');
    expect(
      screen.getByRole('button', { name: 'Quiet' }).getAttribute('aria-current')
    ).toBeNull();
  });

  it('folds agents past the fifth behind a row that expands in place', () => {
    const { container } = renderSection({
      roster: rosterOf(
        ['a', 'b', 'c', 'd', 'e', 'f', 'g'].map((id) =>
          saved(id, `Agent ${id}`)
        )
      ),
    });
    const rows = () => container.querySelectorAll('[data-personified-agent]');

    // jsdom has no scrolling; folding scrolls back to the toggle.
    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;

    expect(rows()).toHaveLength(5);
    fireEvent.click(screen.getByRole('button', { name: '2 more' }));
    expect(rows()).toHaveLength(7);
    expect(scrollIntoView).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Show fewer' }));
    expect(rows()).toHaveLength(5);
    expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest' });
  });

  it('invites the first agent when there are none', () => {
    const { container, onCreateAgent } = renderSection({});

    expect(container.querySelector('[data-personified-agent]')).toBeNull();
    fireEvent.click(
      screen.getByRole('button', { name: 'Create your first agent' })
    );
    fireEvent.click(screen.getByRole('button', { name: 'New agent' }));
    expect(onCreateAgent).toHaveBeenCalledTimes(2);
  });

  it('shows loading rows instead of an invitation while agents load', () => {
    renderSection({ loading: true });

    expect(screen.getByRole('status', { name: 'Loading agents' })).toBeTruthy();
    expect(screen.queryByText('Create your first agent')).toBeNull();
  });

  it('filters agents by name and hides when the search matches none', () => {
    const [search, setSearch] = createSignal('wri');
    const roster = rosterOf([
      saved('scout', 'Scout'),
      saved('writer', 'Writer'),
    ]);
    const { container } = render(() => (
      <PersonifiedAgentsSection
        roster={roster}
        loading={false}
        availabilityLoading={false}
        error={false}
        conversations={[]}
        search={search()}
        onOpenAgent={() => {}}
        onCreateAgent={() => {}}
      />
    ));

    expect(screen.queryByRole('button', { name: 'Scout' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Writer' })).toBeTruthy();

    setSearch('nobody');
    expect(container.querySelector('[data-personified-agents]')).toBeNull();
  });

  it('says why an agent cannot run and dims it once status is known', () => {
    const [availabilityLoading, setAvailabilityLoading] = createSignal(true);
    const roster = rosterOf(
      [
        saved('coder', 'Coder', {
          harness: 'macrod',
          harness_id: 'machine-1',
        }),
      ],
      [{ id: 'machine-1', name: 'Mac', connected: false }]
    );
    const { container } = render(() => (
      <PersonifiedAgentsSection
        roster={roster}
        loading={false}
        availabilityLoading={availabilityLoading()}
        error={false}
        conversations={[session('last', 'coder')]}
        search=""
        onOpenAgent={() => {}}
        onCreateAgent={() => {}}
      />
    ));
    const row = () =>
      container.querySelector<HTMLElement>('[data-personified-agent="coder"]');

    expect(row()?.hasAttribute('data-unavailable')).toBe(false);
    expect(row()?.textContent).toContain('Title of last');

    setAvailabilityLoading(false);
    expect(row()?.hasAttribute('data-unavailable')).toBe(true);
    expect(row()?.textContent).toContain('Its machine is disconnected');
  });

  it('leads with the most recently active agent, a new one included', () => {
    const made = (id: string, createdAt: string) =>
      saved(id, id, {
        bot: {
          id,
          name: id,
          handle: id,
          created_at: createdAt,
          owner: { type: 'user', user_id: 'macro|me@example.com' },
        },
      });
    const { container } = renderSection({
      roster: rosterOf([
        made('a', '2026-01-01T00:00:00Z'),
        made('b', '2026-01-02T00:00:00Z'),
        made('c', '2026-01-03T00:00:00Z'),
        made('d', '2026-01-04T00:00:00Z'),
        made('e', '2026-01-05T00:00:00Z'),
        made('f', '2026-01-06T00:00:00Z'),
        made('just-made', '2026-11-20T00:00:00Z'),
      ]),
      conversations: [
        session('recent', 'a', { updatedAt: '2026-11-10T00:00:00Z' }),
      ],
    });
    const ids = [...container.querySelectorAll('[data-personified-agent]')].map(
      (row) => row.getAttribute('data-personified-agent')
    );

    expect(ids).toEqual(['just-made', 'a', 'f', 'e', 'd']);
  });

  it('says a just-sent conversation is starting until it has a name', () => {
    const { row } = renderSection({
      roster: rosterOf([saved('scout', 'Scout'), saved('writer', 'Writer')]),
      conversations: [
        session('sent', 'scout', {
          name: 'Agent session',
          turnState: 'starting',
        }),
        session('unnamed', 'writer', { name: 'Agent session' }),
      ],
    });

    expect(row('scout')?.textContent).toContain('Starting…');
    expect(row('scout')?.textContent).not.toContain('Agent session');
    expect(row('writer')?.textContent).toContain('Untitled conversation');
  });

  it('keeps the fold control outside the list and caps only a long one', () => {
    const { container } = renderSection({
      roster: rosterOf(
        Array.from({ length: 12 }, (_, index) =>
          saved(`agent-${index}`, `Agent ${index}`)
        )
      ),
    });
    const list = () =>
      container.querySelector<HTMLElement>('nav[aria-label="Your agents"]');
    const more = () =>
      container.querySelector<HTMLElement>('[data-personified-agents-more]');

    expect(list()?.contains(more())).toBe(false);
    expect(list()?.style.maxHeight).toBe('');

    fireEvent.click(screen.getByRole('button', { name: '7 more' }));
    expect(container.querySelectorAll('[data-personified-agent]')).toHaveLength(
      12
    );
    expect(list()?.style.maxHeight).toContain('10 * 58px');
    expect(list()?.contains(more())).toBe(false);
  });

  it('draws a picked look and deals the other agents different hues', () => {
    const { row } = renderSection({
      roster: rosterOf([
        saved('a', 'A'),
        saved('b', 'B'),
        saved('picked', 'Picked'),
      ]),
      lookOf: (agentId) =>
        agentId === 'picked'
          ? { colour: 'slate', background: 'orbit' }
          : undefined,
    });
    const look = (id: string) => {
      const svg = row(id)?.querySelector('svg[data-portrait-palette]');
      return [
        svg?.getAttribute('data-portrait-palette'),
        svg?.getAttribute('data-portrait-background'),
      ];
    };

    expect(look('picked')).toEqual(['slate', 'orbit']);
    expect(look('a')[0]).not.toBe(look('b')[0]);
  });
});
