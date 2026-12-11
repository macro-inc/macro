import { describe, expect, test } from 'bun:test';
import { dashboardPage } from './dashboard';
import {
  canReset,
  canSave,
  flipRequest,
  loadedFrom,
  move,
  parseQuery,
  RESET_ALL,
  restoreAllRequests,
  restoreRequest,
  SAVE,
  search,
  type State,
  target,
} from './palette';

const state = (over: Partial<State> = {}): State => ({
  file: '/repo/feature-flags.json.local',
  unsaved: false,
  flags: {
    'enable-calendar-ui': { enabled: true, source: 'declared', local: true, description: 'The calendar UI.' },
    'enable-calendar-tasks': { enabled: false, source: 'declared', local: false, description: 'Tasks on the calendar.' },
    'enable-gantt': { enabled: true, source: 'declared', local: true, description: 'Gantt charts.' },
    'claude-cloud': { enabled: true, source: 'override', local: false, description: 'Cloud agents.' },
  },
  ...over,
});

describe('header', () => {
  test('loads from feature-flags.json until the overrides file holds something', () => {
    expect(loadedFrom(state())).toBe('feature-flags.json');
    const saved = state();
    saved.flags['claude-cloud'].saved = true;
    expect(loadedFrom(saved)).toBe('feature-flags.json.local');
  });

  test('Save shows with unsaved changes; Reset when any flag differs from the defaults', () => {
    expect(canSave(state())).toBe(false);
    expect(canSave(state({ unsaved: true }))).toBe(true);
    expect(canReset(state())).toBe(true);
    const none = state();
    none.flags['claude-cloud'] = { enabled: false, source: 'declared', local: false };
    expect(canReset(none)).toBe(false);
  });
});

describe('search', () => {
  test('no words lists every flag alphabetically', () => {
    expect(search(state(), '').keys).toEqual(['claude-cloud', 'enable-calendar-tasks', 'enable-calendar-ui', 'enable-gantt']);
  });

  test('words match keys before descriptions, and every word must match', () => {
    expect(search(state(), 'calendar').keys).toEqual(['enable-calendar-tasks', 'enable-calendar-ui']);
    expect(search(state(), 'calendar tasks').keys).toEqual(['enable-calendar-tasks']);
    expect(search(state(), 'charts').keys).toEqual(['enable-gantt']);
    expect(search(state(), 'nothing-like-this').keys).toEqual([]);
  });

  test('an exact key goes first and is the target', () => {
    const m = search(state(), 'enable-calendar-ui');
    expect(m.exact).toBe('enable-calendar-ui');
    expect(m.keys[0]).toBe('enable-calendar-ui');
    expect(target(m, { picked: false, index: 0 })).toBe('enable-calendar-ui');
  });

  test('filters', () => {
    expect(parseQuery('is:on Gantt')).toEqual({ words: ['gantt'], filters: ['is:on'] });
    expect(search(state(), 'is:changed').keys).toEqual(['claude-cloud']);
    expect(search(state(), 'is:off').keys).toEqual(['enable-calendar-tasks']);
    expect(search(state(), 'is:on calendar').keys).toEqual(['enable-calendar-ui']);
  });
});

describe('keyboard', () => {
  test('Enter flips the only match, nothing when several match until one is picked', () => {
    const one = search(state(), 'gantt');
    expect(target(one, { picked: false, index: 0 })).toBe('enable-gantt');
    const many = search(state(), 'calendar');
    expect(target(many, { picked: false, index: 0 })).toBeNull();
    const picked = move(many, { picked: false, index: 0 }, 1);
    expect(picked).toEqual({ picked: true, index: 0 });
    expect(target(many, move(many, picked, 1))).toBe('enable-calendar-ui');
  });

  test('arrows stay inside the list, and the first press picks the exact match', () => {
    const all = search(state(), '');
    expect(move(all, { picked: true, index: 0 }, -1).index).toBe(0);
    expect(move(all, { picked: true, index: 3 }, 1).index).toBe(3);
    const exact = search(state(), 'enable-calendar-ui');
    expect(move(exact, { picked: false, index: 0 }, 1)).toEqual({ picked: true, index: 0 });
    expect(move(search(state(), 'zzz'), { picked: false, index: 0 }, 1)).toEqual({ picked: false, index: 0 });
  });
});

describe('requests', () => {
  test('a flip overrides, and flipping back to the default drops the override', () => {
    expect(flipRequest(state(), 'enable-gantt')).toEqual({ method: 'PUT', path: 'api/flags/enable-gantt', body: { enabled: false } });
    expect(flipRequest(state(), 'claude-cloud')).toEqual({ method: 'POST', path: 'api/flags/claude-cloud/reset' });
  });

  test('undo puts flags back the way they were', () => {
    const before = state();
    expect(restoreRequest(before, 'claude-cloud')).toEqual({ method: 'PUT', path: 'api/flags/claude-cloud', body: { enabled: true } });
    expect(restoreRequest(before, 'enable-gantt')).toEqual({ method: 'POST', path: 'api/flags/enable-gantt/reset' });
    expect(restoreAllRequests(before)).toEqual([{ method: 'PUT', path: 'api/flags/claude-cloud', body: { enabled: true } }]);
  });

  test('save and reset use the existing override routes', () => {
    expect(SAVE).toEqual({ method: 'POST', path: 'api/overrides/save' });
    expect(RESET_ALL).toEqual({ method: 'POST', path: 'api/overrides/clear' });
  });
});

describe('page', () => {
  test('inlines the logic and keeps to the spec', () => {
    const page = dashboardPage();
    expect(page).not.toContain('/*PALETTE*/');
    expect(page).toContain('function search(');
    expect(page).toContain('>Flag Pig</h1>');
    expect(page).not.toMatch(/declared/i);
    expect(page).not.toMatch(/gradient\(/);
    expect(page).not.toMatch(/Discard|Review/);
  });
});
