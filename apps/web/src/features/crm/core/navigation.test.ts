import { describe, expect, it } from 'vitest';
import { isCrmListConfig, isRecentlyActive } from './navigation';

const now = Date.parse('2026-09-16T12:00:00Z');
const daysAgo = (days: number) => new Date(now - days * 86400000).toISOString();
describe('CRM interaction views', () => {
  it('recent activity excludes missing, invalid, future and older timestamps', () => {
    for (const value of [null, 'invalid', daysAgo(-1), daysAgo(8)]) {
      expect(isRecentlyActive(value, now)).toBe(false);
    }
    expect(isRecentlyActive(daysAgo(7), now)).toBe(true);
  });
});
describe('CRM collection storage', () => {
  it('accepts empty collections without mistaking saved filters for lists', () => {
    expect(
      isCrmListConfig({ kind: 'crm-list', teamId: 'team', companyIds: [] })
    ).toBe(true);
    expect(isCrmListConfig({ kind: 'crm', filters: {} })).toBe(false);
  });
  it('rejects malformed membership and missing team scope', () => {
    expect(
      isCrmListConfig({
        kind: 'crm-list',
        teamId: 'team',
        companyIds: ['id', 2],
      })
    ).toBe(false);
    expect(isCrmListConfig({ kind: 'crm-list', companyIds: ['id'] })).toBe(
      false
    );
  });
});
