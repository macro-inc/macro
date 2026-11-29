import { beforeEach, expect, it, vi } from 'vitest';

const telemetry = vi.hoisted(() => ({ error: vi.fn() }));
vi.mock('@macro-inc/observability', () => ({ Telemetry: telemetry }));

const {
  reportUntranslatableSoupList,
  resetUntranslatableSoupListLog,
  untranslatableSoupInput,
  untranslatableSoupList,
} = await import('./untranslatable');
const {
  mapChannelType,
  mapDocumentSubType,
  mapEmailView,
  UnsupportedGraphqlSoupError,
} = await import('./filter-ast');

const SECRET_ID = '11111111-2222-3333-4444-555555555555';

function refusal(compile: () => unknown) {
  try {
    compile();
  } catch (error) {
    if (error instanceof UnsupportedGraphqlSoupError)
      return untranslatableSoupInput(error);
    throw error;
  }
  throw new Error('the compiler accepted the value');
}

beforeEach(() => {
  vi.clearAllMocks();
  resetUntranslatableSoupListLog();
});

it('names the reason an input could not be built', () => {
  const error = refusal(() => mapEmailView('archive'));
  expect(error.telemetryAttributes).toEqual({
    'soup.untranslatable.reason': 'email view',
  });
  expect(error.message).toBe(
    'GraphQL Soup cannot translate this list: email view'
  );
});

it.each([
  ['document subType', () => mapDocumentSubType(SECRET_ID)],
  ['channel type', () => mapChannelType(SECRET_ID)],
  ['email view', () => mapEmailView(SECRET_ID)],
  // A value that reads like a name is a value too.
  ['named value', () => mapEmailView('SecretName')],
])('keeps a rejected %s out of the error', (_case, compile) => {
  const error = refusal(compile);
  const text = `${error.message} ${JSON.stringify(error.telemetryAttributes)}`;
  expect(text).not.toContain(SECRET_ID);
  expect(text).not.toContain('SecretName');
});

it('bounds the reason', () => {
  const error = untranslatableSoupInput(
    new UnsupportedGraphqlSoupError('r'.repeat(500))
  );
  expect(error.telemetryAttributes['soup.untranslatable.reason']).toHaveLength(
    120
  );
});

it('logs each reason once', () => {
  reportUntranslatableSoupList(refusal(() => mapEmailView('archive')));
  reportUntranslatableSoupList(refusal(() => mapEmailView('archive')));
  reportUntranslatableSoupList(refusal(() => mapChannelType('archive')));
  expect(telemetry.error).toHaveBeenCalledTimes(2);
  expect(telemetry.error).toHaveBeenNthCalledWith(
    1,
    expect.objectContaining({ name: 'UntranslatableSoupListError' }),
    { surface: 'soup-list' }
  );
});

it('has no error for a REST request GraphQL can answer', () => {
  expect(
    untranslatableSoupList({
      params: { limit: 10, sort_method: 'updated_at' },
      body: { df: { l: { id: SECRET_ID } } },
    })
  ).toBeUndefined();
  expect(
    untranslatableSoupList({
      params: { limit: 10, sort_method: 'frecency' },
      body: {},
    })?.telemetryAttributes
  ).toEqual({ 'soup.untranslatable.reason': 'sort_method frecency' });
});
