import { describe, expect, it } from 'vitest';
import { projectSections, shownProjectSection } from './project';
import { parseProjectRoute, projectRouteId } from './route';

const id = '01992d2f-8444-7000-8000-000000000001';

describe('project navigation', () => {
  it.each(['overview', 'tasks', 'files', 'time'] as const)(
    'restores project identity and the %s section independently of component params',
    (section) => {
      const route = { id, section };
      expect(projectRouteId(route)).toBe(`initiative-view~${id}~${section}`);
      expect(parseProjectRoute(projectRouteId(route))).toEqual(route);
    }
  );

  it('restores legacy activity links as Overview', () => {
    expect(parseProjectRoute(`initiative-view~${id}~activity`)).toEqual({
      id,
      section: 'overview',
    });
  });

  it('rejects folder identities, invalid ids and unsupported sections', () => {
    for (const route of [
      'project~folder',
      'initiative-view~bad-id',
      `initiative-view~${id}~board`,
      `initiative-view~${id}~tasks~extra`,
    ]) {
      expect(parseProjectRoute(route)).toBeUndefined();
    }
  });
});

it('restores exact discussions on Overview, including legacy Activity links', () => {
  const discussionId = '01992d2f-8444-7000-8000-000000000002';
  const route = { id, section: 'overview' as const, discussionId };
  expect(projectRouteId(route)).toBe(
    `initiative-view~${id}~overview~${discussionId}`
  );
  expect(parseProjectRoute(projectRouteId(route))).toEqual(route);
  expect(
    parseProjectRoute(`initiative-view~${id}~activity~${discussionId}`)
  ).toEqual(route);
  expect(
    parseProjectRoute(`initiative-view~${id}~tasks~${discussionId}`)
  ).toBeUndefined();
  expect(
    parseProjectRoute(`initiative-view~${id}~activity~${discussionId}~extra`)
  ).toBeUndefined();
  expect(
    parseProjectRoute(`initiative-view~${id}~overview~invalid`)
  ).toBeUndefined();
  expect(parseProjectRoute(`initiative-view~${id}~overview~`)).toBeUndefined();
});

describe('project sections', () => {
  it('offers Files and Time only while their flags are on', () => {
    expect(projectSections(true)).toEqual(['overview', 'tasks', 'time']);
    expect(projectSections(false)).toEqual(['overview', 'tasks']);
    expect(projectSections(false, true)).toEqual([
      'overview',
      'tasks',
      'files',
    ]);
    expect(projectSections(true, true)).toEqual([
      'overview',
      'tasks',
      'files',
      'time',
    ]);
  });

  it('shows a gated link as the Overview once its flag is known to be off', () => {
    expect(
      shownProjectSection('time', { enabled: false, loading: false })
    ).toBe('overview');
    expect(shownProjectSection('time', { enabled: false, loading: true })).toBe(
      'time'
    );
    expect(shownProjectSection('time', { enabled: true, loading: false })).toBe(
      'time'
    );
    expect(
      shownProjectSection(
        'files',
        { enabled: false, loading: false },
        { enabled: false, loading: false }
      )
    ).toBe('overview');
    expect(
      shownProjectSection(
        'files',
        { enabled: false, loading: false },
        { enabled: false, loading: true }
      )
    ).toBe('files');
    expect(
      shownProjectSection(
        'files',
        { enabled: false, loading: false },
        { enabled: true, loading: false }
      )
    ).toBe('files');
    expect(
      shownProjectSection('tasks', { enabled: false, loading: false })
    ).toBe('tasks');
  });
});
