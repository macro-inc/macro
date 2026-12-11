import type { SplitId } from '@components/app/split-layout/layoutManager';
import { describe, expect, it } from 'vitest';
import {
  crmPipelineContent,
  crmRecordYieldContent,
} from './crm-hosted-content';
import {
  focusShownPipeline,
  openCrmRecordWithSplit,
} from './navigation-adapter';

const splitId = (id: string) => id as SplitId;

function createSplitFixture() {
  let active: SplitId = splitId('record-split');
  let activeWhenOpened: SplitId | undefined;
  const opened: Array<{
    content: unknown;
    options: Record<string, unknown> | undefined;
  }> = [];

  const makeSplit = (id: string) => {
    const typed = splitId(id);
    return {
      id: typed,
      activate() {
        active = typed;
      },
    };
  };

  const recordSplit = makeSplit('record-split');
  const listSplit = makeSplit('list-split');

  return {
    recordSplit,
    listSplit,
    opened,
    active: () => active,
    activeWhenOpened: () => activeWhenOpened,
    setActive(id: SplitId) {
      active = id;
    },
    layout: {
      openWithSplit(content: unknown, options?: Record<string, unknown>) {
        activeWhenOpened = active;
        opened.push({ content, options });
        if (options?.allowDuplicate === false) active = recordSplit.id;
        return { status: 'navigating' as const };
      },
    },
    showingRecord(exclude?: SplitId) {
      return exclude === recordSplit.id ? undefined : recordSplit;
    },
  };
}

describe('openCrmRecordWithSplit', () => {
  const contact = { type: 'contact' as const, id: 'maya' };

  it('brings up and focuses a split already showing the record on desktop Shift-click', () => {
    const fixture = createSplitFixture();
    let queriedExclude: SplitId | undefined;

    openCrmRecordWithSplit(
      fixture.layout,
      contact,
      { activate: true, preferNewSplit: true },
      {
        paneShowing: (_content, exclude) => {
          queriedExclude = exclude;
          return fixture.showingRecord(exclude);
        },
        activeSplit: () =>
          fixture.active() === fixture.recordSplit.id
            ? fixture.recordSplit
            : fixture.listSplit,
      },
      fixture.listSplit,
      false
    );

    expect(queriedExclude).toBe(fixture.listSplit.id);
    expect(fixture.activeWhenOpened()).toBe(fixture.listSplit.id);
    expect(fixture.active()).toBe(fixture.recordSplit.id);
    expect(fixture.opened).toEqual([
      {
        content: crmRecordYieldContent(contact),
        options: {
          activate: true,
          preferNewSplit: false,
          focusShownPane: true,
          allowDuplicate: false,
          search: {},
        },
      },
    ]);
  });

  it('yields an email target directly without wrapping it as a CRM record route', () => {
    const fixture = createSplitFixture();
    fixture.setActive(fixture.listSplit.id);
    const email = { type: 'email' as const, id: 'thread-1' };

    openCrmRecordWithSplit(
      fixture.layout,
      email,
      { activate: true, preferNewSplit: true },
      {
        paneShowing: () => fixture.recordSplit,
        activeSplit: () => fixture.listSplit,
      },
      fixture.listSplit,
      false
    );

    expect(fixture.active()).toBe(fixture.recordSplit.id);
    expect(fixture.opened).toEqual([
      {
        content: email,
        options: {
          activate: true,
          preferNewSplit: false,
          focusShownPane: true,
          allowDuplicate: false,
          search: {},
        },
      },
    ]);
  });

  it('opens a new split when no other split shows the record', () => {
    const fixture = createSplitFixture();
    fixture.setActive(fixture.listSplit.id);

    openCrmRecordWithSplit(
      fixture.layout,
      contact,
      { activate: true, preferNewSplit: true },
      { paneShowing: () => undefined, activeSplit: () => fixture.listSplit },
      fixture.listSplit,
      false
    );

    expect(fixture.opened).toEqual([
      {
        content: contact,
        options: {
          activate: true,
          preferNewSplit: true,
        },
      },
    ]);
  });

  it('does not count the source split itself as showing the record elsewhere', () => {
    const fixture = createSplitFixture();

    openCrmRecordWithSplit(
      fixture.layout,
      contact,
      { activate: true, preferNewSplit: true },
      {
        paneShowing: (_content, exclude) => fixture.showingRecord(exclude),
        activeSplit: () => fixture.recordSplit,
      },
      fixture.recordSplit,
      false
    );

    expect(fixture.opened).toEqual([
      {
        content: contact,
        options: {
          activate: true,
          preferNewSplit: true,
        },
      },
    ]);
  });

  it('keeps stacked touch navigation without yielding to another split', () => {
    const fixture = createSplitFixture();
    fixture.setActive(fixture.listSplit.id);

    openCrmRecordWithSplit(
      fixture.layout,
      contact,
      { activate: true, preferNewSplit: false },
      {
        paneShowing: (_content, exclude) => fixture.showingRecord(exclude),
        activeSplit: () => fixture.listSplit,
      },
      fixture.listSplit,
      true
    );

    expect(fixture.opened).toEqual([
      {
        content: contact,
        options: {
          activate: true,
          preferNewSplit: false,
        },
      },
    ]);
  });
});

describe('focusShownPipeline', () => {
  it('brings up and focuses another split already showing the pipeline on desktop', () => {
    const fixture = createSplitFixture();
    let queriedExclude: SplitId | undefined;

    const focused = focusShownPipeline(
      fixture.layout,
      'renewals',
      {
        paneShowing: (_content, exclude) => {
          queriedExclude = exclude;
          return fixture.showingRecord(exclude);
        },
        activeSplit: () => fixture.listSplit,
      },
      fixture.listSplit,
      false
    );

    expect(focused).toBe(true);
    expect(queriedExclude).toBe(fixture.listSplit.id);
    expect(fixture.activeWhenOpened()).toBe(fixture.listSplit.id);
    expect(fixture.active()).toBe(fixture.recordSplit.id);
    expect(fixture.opened).toEqual([
      {
        content: crmPipelineContent('renewals'),
        options: {
          referredFrom: 'sidebar',
          activate: true,
          preferNewSplit: false,
          search: {},
          allowDuplicate: false,
          focusShownPane: true,
        },
      },
    ]);
  });

  it('leaves the open to the caller when only its own split shows the pipeline', () => {
    const fixture = createSplitFixture();

    const focused = focusShownPipeline(
      fixture.layout,
      'renewals',
      {
        paneShowing: (_content, exclude) => fixture.showingRecord(exclude),
        activeSplit: () => fixture.recordSplit,
      },
      fixture.recordSplit,
      false
    );

    expect(focused).toBe(false);
    expect(fixture.opened).toEqual([]);
  });

  it('keeps touch opens in their own split', () => {
    const fixture = createSplitFixture();
    fixture.setActive(fixture.listSplit.id);

    const focused = focusShownPipeline(
      fixture.layout,
      'renewals',
      {
        paneShowing: (_content, exclude) => fixture.showingRecord(exclude),
        activeSplit: () => fixture.listSplit,
      },
      fixture.listSplit,
      true
    );

    expect(focused).toBe(false);
    expect(fixture.opened).toEqual([]);
  });
});
