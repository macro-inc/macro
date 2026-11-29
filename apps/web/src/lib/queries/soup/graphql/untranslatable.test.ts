import { beforeEach, expect, it, vi } from 'vitest';

const telemetry = vi.hoisted(() => ({ error: vi.fn() }));
vi.mock('@macro-inc/observability', () => ({ Telemetry: telemetry }));

const {
  reportUntranslatableSoupList,
  resetUntranslatableSoupListLog,
  untranslatableSoupList,
} = await import('./untranslatable');

const SECRET_ID = '11111111-2222-3333-4444-555555555555';

beforeEach(() => {
  vi.clearAllMocks();
  resetUntranslatableSoupListLog();
});

it('has no error for a request GraphQL can answer', () => {
  expect(
    untranslatableSoupList({
      params: { limit: 10, sort_method: 'updated_at' },
      body: { df: { l: { id: SECRET_ID } } },
    })
  ).toBeUndefined();
});

it('names the reason and shape of an untranslatable request without values', () => {
  const error = untranslatableSoupList({
    params: { limit: 10, sort_method: 'frecency' },
    body: { df: { l: { id: SECRET_ID } }, emailView: 'inbox' },
  });
  expect(error?.telemetryAttributes).toEqual({
    'soup.untranslatable.reason': 'sort_method frecency',
    'soup.untranslatable.shape':
      'sort=frecency group=none view=inbox targets=df',
    'soup.untranslatable.kind': 'flat',
  });
  expect(error?.message).not.toContain(SECRET_ID);
});

it('names a grouped request as grouped', () => {
  const error = untranslatableSoupList({
    params: { sort_method: 'notified_at' },
    body: {},
    groupBy: { type: 'entity_type' },
  });
  expect(error?.telemetryAttributes['soup.untranslatable.kind']).toBe(
    'grouped'
  );
});

it.each([
  ['document subType', { df: { l: { dst: SECRET_ID } } }],
  ['file association', { df: { l: { fa: `assoc:${SECRET_ID}` } } }],
  ['email view', { emailView: SECRET_ID }],
  ['literal key', { calf: { l: { [SECRET_ID]: true } } }],
  // A key that reads like a name is a value too.
  ['named literal key', { df: { l: { SecretName: true } } }],
  ['CRM association key', { crma: { SecretName: 'id' } }],
])('keeps a rejected %s out of the error', (_case, body) => {
  const error = untranslatableSoupList({
    params: { limit: 10, sort_method: 'updated_at' },
    body: body as never,
  });
  expect(error).toBeDefined();
  const text = `${error?.message} ${JSON.stringify(error?.telemetryAttributes)}`;
  expect(text).not.toContain(SECRET_ID);
  expect(text).not.toContain('SecretName');
});

it('logs each reason and shape once', () => {
  const request = { params: { sort_method: 'frecency' }, body: {} } as const;
  reportUntranslatableSoupList(untranslatableSoupList(request)!);
  reportUntranslatableSoupList(untranslatableSoupList(request)!);
  expect(telemetry.error).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ name: 'UntranslatableSoupListError' }),
    { surface: 'soup-list' }
  );
});
