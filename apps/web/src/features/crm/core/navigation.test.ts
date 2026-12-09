import { describe, expect, it } from 'vitest';
import {
  createCrmRecordOpeners,
  isCrmListConfig,
  isModifiedOpenEvent,
  isRecentlyActive,
  type OpenTriggerEvent,
} from './navigation';
import type { CrmRecordRef } from './record';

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

const PLAIN_CLICK: OpenTriggerEvent = {
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  button: 0,
};

const PLAIN_ENTER: OpenTriggerEvent = {
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
};

function createOpenerFixture(options: { inlinePreview?: boolean } = {}) {
  let inlinePreview = options.inlinePreview ?? true;
  let focusedRow: string | undefined;
  const shown: CrmRecordRef[] = [];
  const splits: Array<{
    record: { type: 'company' | 'contact'; id: string };
    options?: { activate?: boolean; preferNewSplit?: boolean };
  }> = [];

  const openers = createCrmRecordOpeners({
    isAccessDenied: () => false,
    isInlinePreview: () => inlinePreview,
    focusRow: (id) => {
      focusedRow = id;
    },
    showRecord: (record) => {
      shown.push(record);
    },
    openWithSplit: (record, splitOptions) => {
      splits.push({ record, options: splitOptions });
    },
  });

  return {
    ...openers,
    focusedRow: () => focusedRow,
    shown,
    splits,
    setInlinePreview(next: boolean) {
      inlinePreview = next;
    },
  };
}

describe('CRM record opening', () => {
  it('treats modified clicks and keys as split or tab opens instead of inline', () => {
    expect(isModifiedOpenEvent()).toBe(false);
    expect(isModifiedOpenEvent(PLAIN_CLICK)).toBe(false);
    expect(isModifiedOpenEvent(PLAIN_ENTER)).toBe(false);
    expect(isModifiedOpenEvent({ ...PLAIN_CLICK, shiftKey: true })).toBe(true);
    expect(isModifiedOpenEvent({ ...PLAIN_ENTER, shiftKey: true })).toBe(true);
    expect(isModifiedOpenEvent({ ...PLAIN_CLICK, metaKey: true })).toBe(true);
    expect(isModifiedOpenEvent({ ...PLAIN_CLICK, ctrlKey: true })).toBe(true);
    expect(isModifiedOpenEvent({ ...PLAIN_CLICK, altKey: true })).toBe(true);
    expect(isModifiedOpenEvent({ ...PLAIN_CLICK, button: 1 })).toBe(true);
  });

  it('declines Shift and modified list clicks so split navigation handles them', () => {
    const fixture = createOpenerFixture();
    const person = { type: 'crm_contact', id: 'c1', name: 'Maya' };

    expect(
      fixture.openListRecord(person, { ...PLAIN_CLICK, shiftKey: true })
    ).toBe(false);
    expect(
      fixture.openListRecord(person, { ...PLAIN_CLICK, metaKey: true })
    ).toBe(false);
    expect(fixture.openListRecord(person, { ...PLAIN_CLICK, button: 1 })).toBe(
      false
    );
    expect(fixture.focusedRow()).toBeUndefined();
    expect(fixture.shown).toEqual([]);

    expect(fixture.openListRecord(person, PLAIN_CLICK)).toBe(true);
    expect(fixture.focusedRow()).toBe('c1');
    expect(fixture.shown).toEqual([
      { type: 'contact', id: 'c1', name: 'Maya' },
    ]);
  });

  it('hands Shift-click and Shift+Enter on pipeline rows to split navigation on desktop', () => {
    const fixture = createOpenerFixture({ inlinePreview: true });
    const company = { type: 'company' as const, id: 'co1' };

    fixture.openPipelineRecord(company, PLAIN_CLICK);
    fixture.openPipelineRecord(company, { ...PLAIN_CLICK, altKey: true });
    expect(fixture.shown).toEqual([
      { type: 'company', id: 'co1', name: '' },
      { type: 'company', id: 'co1', name: '' },
    ]);
    expect(fixture.splits).toEqual([]);

    fixture.openPipelineRecord(company, { ...PLAIN_CLICK, shiftKey: true });
    fixture.openPipelineRecord(company, { ...PLAIN_ENTER, shiftKey: true });
    expect(fixture.splits).toEqual([
      { record: company, options: { activate: true, preferNewSplit: true } },
      { record: company, options: { activate: true, preferNewSplit: true } },
    ]);
    expect(fixture.shown).toHaveLength(2);

    fixture.setInlinePreview(false);
    fixture.openPipelineRecord(company, PLAIN_CLICK);
    expect(fixture.splits).toEqual([
      { record: company, options: { activate: true, preferNewSplit: true } },
      { record: company, options: { activate: true, preferNewSplit: true } },
      { record: company, options: { activate: true, preferNewSplit: false } },
    ]);
  });
});
