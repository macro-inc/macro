import type { SplitId } from '@components/app/split-layout/layoutManager';
import { describe, expect, it, vi } from 'vitest';
import { crmRecordYieldContent } from './crm-hosted-content';
import { openCrmRecordWithSplit } from './navigation-adapter';

const splitId = (id: string) => id as SplitId;

const makeSplit = (id: string) => ({
  id: splitId(id),
  activate: vi.fn(),
});

describe('openCrmRecordWithSplit', () => {
  const contact = { type: 'contact' as const, id: 'maya' };
  const recordSplit = makeSplit('record-split');
  const listSplit = makeSplit('list-split');

  const showingRecord = (exclude?: SplitId) =>
    exclude === recordSplit.id ? undefined : recordSplit;

  it('brings up and focuses a split already showing the record on desktop Shift-click', () => {
    const callOrder: string[] = [];
    const sourceSplit = {
      id: listSplit.id,
      activate: vi.fn(() => callOrder.push('activate-source')),
    };
    const openWithSplit = vi.fn(() => {
      callOrder.push('open-with-split');
      return { status: 'navigating' as const };
    });
    const paneShowing = vi.fn((_content: unknown, exclude?: SplitId) =>
      showingRecord(exclude)
    );

    openCrmRecordWithSplit(
      { openWithSplit },
      contact,
      { activate: true, preferNewSplit: true },
      { paneShowing, activeSplit: () => recordSplit },
      sourceSplit,
      false
    );

    expect(paneShowing).toHaveBeenCalledWith(contact, listSplit.id);
    expect(callOrder).toEqual(['activate-source', 'open-with-split']);
    expect(openWithSplit).toHaveBeenCalledWith(crmRecordYieldContent(contact), {
      activate: true,
      preferNewSplit: false,
      focusShownPane: true,
      allowDuplicate: false,
      search: {},
    });
  });

  it('yields an email target directly without wrapping it as a CRM record route', () => {
    const email = { type: 'email' as const, id: 'thread-1' };
    const openWithSplit = vi.fn(() => ({ status: 'navigating' as const }));

    openCrmRecordWithSplit(
      { openWithSplit },
      email,
      { activate: true, preferNewSplit: true },
      { paneShowing: () => recordSplit, activeSplit: () => listSplit },
      listSplit,
      false
    );

    expect(openWithSplit).toHaveBeenCalledWith(email, {
      activate: true,
      preferNewSplit: false,
      focusShownPane: true,
      allowDuplicate: false,
      search: {},
    });
  });

  it('opens a new split when no other split shows the record', () => {
    const openWithSplit = vi.fn(() => ({ status: 'navigating' as const }));

    openCrmRecordWithSplit(
      { openWithSplit },
      contact,
      { activate: true, preferNewSplit: true },
      { paneShowing: () => undefined, activeSplit: () => listSplit },
      listSplit,
      false
    );

    expect(openWithSplit).toHaveBeenCalledWith(contact, {
      activate: true,
      preferNewSplit: true,
    });
  });

  it('does not count the source split itself as showing the record elsewhere', () => {
    const openWithSplit = vi.fn(() => ({ status: 'navigating' as const }));

    openCrmRecordWithSplit(
      { openWithSplit },
      contact,
      { activate: true, preferNewSplit: true },
      {
        paneShowing: (_content, exclude) => showingRecord(exclude),
        activeSplit: () => recordSplit,
      },
      recordSplit,
      false
    );

    expect(openWithSplit).toHaveBeenCalledWith(contact, {
      activate: true,
      preferNewSplit: true,
    });
  });

  it('keeps stacked touch navigation without yielding to another split', () => {
    const openWithSplit = vi.fn(() => ({ status: 'navigating' as const }));

    openCrmRecordWithSplit(
      { openWithSplit },
      contact,
      { activate: true, preferNewSplit: false },
      {
        paneShowing: (_content, exclude) => showingRecord(exclude),
        activeSplit: () => listSplit,
      },
      listSplit,
      true
    );

    expect(openWithSplit).toHaveBeenCalledWith(contact, {
      activate: true,
      preferNewSplit: false,
    });
  });
});
