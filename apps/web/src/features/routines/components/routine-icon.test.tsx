import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EntityAppearance } from '../../entity-appearance/core/appearance';
import type { ScheduleDraft } from '../core/draft';
import {
  newScheduleTrigger,
  type RoutineEventName,
  type RoutineTriggerDraft,
  triggerKind,
} from '../core/routine-triggers';
import type { RoutineRow } from '../core/types';
import { RoutineCard } from './routine-card';
import { RoutineEditor } from './routine-editor';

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

afterEach(cleanup);

/** A routine started by one event, such as a channel being created. */
function onEvent(event: RoutineEventName): RoutineTriggerDraft {
  return { id: event, kind: 'event', events: [event] };
}

function draft(name: string, trigger?: RoutineTriggerDraft): ScheduleDraft {
  return {
    name,
    prompt: '',
    triggers: trigger ? [trigger] : [],
    frequency: 'week',
    time: '09:00',
    daysOfWeek: [],
    dayOfMonth: '1',
    target: { kind: 'model', model: '' },
    apps: [],
  };
}

type Case = {
  name: string;
  trigger?: RoutineTriggerDraft;
  appearance?: EntityAppearance;
  enabled: boolean;
};

/** How a routine's tile is painted: its tint classes and its colour. */
function tilePaint(root: ParentNode, within: string) {
  const icon = root.querySelector(`${within} [data-slot="routine-icon"]`);
  const tile = icon?.parentElement;
  if (!tile) throw new Error(`no routine tile in ${within}`);
  return {
    tint: [...tile.classList].filter((name) => /^(text|bg)-/.test(name)).sort(),
    color: tile.style.color,
  };
}

function cardTile(c: Case) {
  const row: RoutineRow = {
    id: 'routine',
    name: c.name,
    createdAt: '',
    when: 'When it happens',
    whenKind: c.trigger ? triggerKind(c.trigger) : undefined,
    appearance: c.appearance,
    does: '',
    group: c.trigger?.kind === 'event' ? 'activity' : 'schedule',
    status: c.enabled ? 'Active' : 'Paused',
    enabled: c.enabled,
    editable: true,
    children: [],
    pausedByParent: false,
  };
  const { container, unmount } = render(() => (
    <RoutineCard
      row={row}
      pending={false}
      stopPending={false}
      onOpen={() => {}}
      onToggle={() => {}}
    />
  ));
  const paint = tilePaint(container, '');
  unmount();
  return paint;
}

function pageTile(c: Case) {
  const { container, unmount } = render(() => (
    <RoutineEditor
      draft={draft(c.name, c.trigger)}
      appearance={c.appearance}
      off={!c.enabled}
      onChange={() => {}}
      tab="settings"
      onTab={() => {}}
      onBack={() => {}}
      steps={<div />}
    />
  ));
  const paint = tilePaint(container, 'header');
  unmount();
  return paint;
}

const CASES: Case[] = [
  {
    name: 'Channel created',
    trigger: onEvent('channel.created'),
    enabled: true,
  },
  {
    name: 'Task created',
    trigger: onEvent('task.created'),
    enabled: true,
  },
  {
    name: 'Weekday mornings',
    trigger: newScheduleTrigger('day'),
    enabled: true,
  },
  {
    name: 'Chosen colour',
    trigger: onEvent('channel.created'),
    appearance: { color: 'red' },
    enabled: true,
  },
  {
    name: 'Turned off',
    trigger: onEvent('channel.created'),
    appearance: { color: 'red' },
    enabled: false,
  },
];

describe('routine tile', () => {
  it.each(CASES)('matches between the list and the page: $name', (c) => {
    expect(pageTile(c)).toEqual(cardTile(c));
  });

  it('tints with the trigger without a chosen colour', () => {
    expect(pageTile(CASES[0]).tint).toEqual(['bg-current/15', 'text-purple']);
    expect(pageTile(CASES[1]).tint).toEqual(['bg-current/15', 'text-green']);
    expect(pageTile(CASES[2]).tint).toEqual(['bg-current/15', 'text-orange']);
  });

  it('tints the whole tile with a chosen colour', () => {
    const paint = pageTile(CASES[3]);
    expect(paint.tint).toEqual(['bg-current/15']);
    expect(paint.color).toBe('rgb(229, 72, 77)');
  });

  it('greys a routine that is off, its chosen colour included', () => {
    const { container, unmount } = render(() => (
      <RoutineEditor
        draft={draft('Off')}
        appearance={{ color: 'red' }}
        off
        onChange={() => {}}
        tab="settings"
        onTab={() => {}}
        onBack={() => {}}
        steps={<div />}
      />
    ));
    const icon = container.querySelector<HTMLElement>(
      'header [data-slot="routine-icon"]'
    );
    expect(icon?.style.color).toBe('');
    expect(tilePaint(container, 'header').color).toBe('');
    unmount();
  });
});
