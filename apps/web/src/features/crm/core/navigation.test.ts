import { describe, expect, it, vi } from 'vitest';
import {
  createCrmRecordOpeners,
  isCrmListConfig,
  isModifiedOpenEvent,
  isRecentlyActive,
  type OpenTriggerEvent,
} from './navigation';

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
    const focusRow = vi.fn();
    const showRecord = vi.fn();
    const openWithSplit = vi.fn();
    const { openListRecord } = createCrmRecordOpeners({
      isAccessDenied: () => false,
      isInlinePreview: () => true,
      focusRow,
      showRecord,
      openWithSplit,
    });
    const person = { type: 'crm_contact', id: 'c1', name: 'Maya' };

    expect(openListRecord(person, { ...PLAIN_CLICK, shiftKey: true })).toBe(
      false
    );
    expect(openListRecord(person, { ...PLAIN_CLICK, metaKey: true })).toBe(
      false
    );
    expect(openListRecord(person, { ...PLAIN_CLICK, button: 1 })).toBe(false);
    expect(focusRow).not.toHaveBeenCalled();
    expect(showRecord).not.toHaveBeenCalled();

    expect(openListRecord(person, PLAIN_CLICK)).toBe(true);
    expect(focusRow).toHaveBeenCalledWith('c1');
    expect(showRecord).toHaveBeenCalledWith({
      type: 'contact',
      id: 'c1',
      name: 'Maya',
    });
  });

  it('hands Shift-click and Shift+Enter on pipeline rows to split navigation on desktop', () => {
    const showRecord = vi.fn();
    const openWithSplit = vi.fn();
    let inlinePreview = true;
    const { openPipelineRecord } = createCrmRecordOpeners({
      isAccessDenied: () => false,
      isInlinePreview: () => inlinePreview,
      focusRow: vi.fn(),
      showRecord,
      openWithSplit,
    });
    const company = { type: 'company' as const, id: 'co1' };

    openPipelineRecord(company, PLAIN_CLICK);
    openPipelineRecord(company, { ...PLAIN_CLICK, altKey: true });
    expect(showRecord).toHaveBeenCalledTimes(2);
    expect(showRecord).toHaveBeenNthCalledWith(1, {
      type: 'company',
      id: 'co1',
      name: '',
    });
    expect(openWithSplit).not.toHaveBeenCalled();

    openPipelineRecord(company, { ...PLAIN_CLICK, shiftKey: true });
    openPipelineRecord(company, { ...PLAIN_ENTER, shiftKey: true });
    expect(openWithSplit).toHaveBeenNthCalledWith(1, company, {
      activate: true,
      preferNewSplit: true,
    });
    expect(openWithSplit).toHaveBeenNthCalledWith(2, company, {
      activate: true,
      preferNewSplit: true,
    });
    expect(showRecord).toHaveBeenCalledTimes(2);

    inlinePreview = false;
    openPipelineRecord(company, PLAIN_CLICK);
    expect(openWithSplit).toHaveBeenNthCalledWith(3, company, {
      activate: true,
      preferNewSplit: false,
    });
  });
});
