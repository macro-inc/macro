import { describe, expect, it } from 'vitest';
import { requestsCatalog } from './catalog-refresh';

const input = (filters: Record<string, unknown>) => ({
  initial: { limit: 100, filters },
});

describe('requestsCatalog', () => {
  it('matches lists that ask for databases or forms', () => {
    expect(
      requestsCatalog(input({ databaseFilter: { literal: { include: true } } }))
    ).toBe(true);
    expect(
      requestsCatalog(
        input({
          formFilter: {
            and: {
              left: { literal: { include: true } },
              right: { literal: { projectId: 'folder' } },
            },
          },
        })
      )
    ).toBe(true);
  });

  it('skips lists that name them only to exclude them, or not at all', () => {
    expect(
      requestsCatalog(input({ databaseFilter: { literal: { id: 'db' } } }))
    ).toBe(false);
    expect(
      requestsCatalog(input({ documentFilter: { literal: { id: 'd' } } }))
    ).toBe(false);
    expect(requestsCatalog(undefined)).toBe(false);
  });
});
