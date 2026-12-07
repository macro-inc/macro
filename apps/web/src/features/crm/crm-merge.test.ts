import type { EntityData } from '@entity';
import { beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import {
  mergeActionLabel,
  mergeCandidates,
  openMerge,
  recordMerge,
  returnFocusToOpener,
  useReturnFocusToRow,
} from './crm-merge';

const access = vi.hoisted(() => ({ allowed: true }));
const split = vi.hoisted(() => ({
  panel: undefined as HTMLElement | undefined,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanel: () => ({ panelRef: () => split.panel }),
}));
vi.mock('@queries/team/teams', () => ({ useIsTeamAdmin: () => () => true }));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => access.allowed,
}));

const company = (id: string, hidden = false) =>
  ({
    type: 'crm_company',
    id,
    name: `Company ${id}`,
    hidden,
    domains: [{ domain: `${id}.example.com` }],
  }) as unknown as EntityData;

const person = (id: string, hidden = false, email: string | null = null) =>
  ({
    type: 'crm_contact',
    id,
    name: `Person ${id}`,
    hidden,
    email: email ?? `${id}@example.com`,
    companyName: 'Acme',
  }) as unknown as EntityData;

beforeEach(() => {
  access.allowed = true;
  recordMerge.close();
});

it('offers a merge only for companies, all live, at most eleven', () => {
  expect(mergeCandidates([company('a'), company('b')])).toEqual({
    recordType: 'company',
    records: [
      { id: 'a', name: 'Company a', identifiers: ['a.example.com'] },
      { id: 'b', name: 'Company b', identifiers: ['b.example.com'] },
    ],
  });
  expect(mergeCandidates([company('a')])?.records).toHaveLength(1);
  expect(mergeCandidates([company('a'), company('b', true)])).toBeUndefined();
  expect(
    mergeCandidates([company('a'), { type: 'document', id: 'd' } as EntityData])
  ).toBeUndefined();
  expect(
    mergeCandidates(Array.from({ length: 12 }, (_, i) => company(`c${i}`)))
  ).toBeUndefined();
});

it('offers a merge of people, all live, never people with companies', () => {
  expect(mergeCandidates([person('a'), person('b')])).toEqual({
    recordType: 'contact',
    records: [
      {
        id: 'a',
        name: 'Person a',
        identifiers: ['a@example.com'],
        company: 'Acme',
      },
      {
        id: 'b',
        name: 'Person b',
        identifiers: ['b@example.com'],
        company: 'Acme',
      },
    ],
  });
  expect(mergeCandidates([person('a'), person('b', true)])).toBeUndefined();
  expect(mergeCandidates([person('a'), company('b')])).toBeUndefined();
  expect(
    mergeCandidates(Array.from({ length: 12 }, (_, i) => person(`p${i}`)))
  ).toBeUndefined();
});

it('names the row menu’s merge for one record or several', () => {
  const label = (entities: EntityData[]) =>
    mergeActionLabel(mergeCandidates(entities)!);
  expect(label([company('a')])).toBe('Merge with…');
  expect(label([company('a'), company('b')])).toBe('Merge companies');
  expect(label([person('a')])).toBe('Merge with…');
  expect(label([person('a'), person('b')])).toBe('Merge people');
});

it('hands the merge to the layout’s dialog, which keeps it while closing', () => {
  const onMerged = vi.fn();
  const returnFocus = vi.fn();
  const selection = mergeCandidates([company('a'), company('b')])!;

  openMerge(selection, { onMerged, returnFocus });
  expect(recordMerge.open()).toBe(true);
  expect(recordMerge.request()).toEqual({
    ...selection,
    onMerged,
    returnFocus,
  });

  recordMerge.close();
  expect(recordMerge.open()).toBe(false);
  expect(recordMerge.request()?.records).toBe(selection.records);

  const next = mergeCandidates([person('c')])!;
  openMerge(next);
  expect(recordMerge.open()).toBe(true);
  expect(recordMerge.request()?.recordType).toBe('contact');
  expect(recordMerge.request()?.records).toBe(next.records);
});

it('opens nothing once CRM access is denied', () => {
  access.allowed = false;
  openMerge(mergeCandidates([person('a'), person('b')])!);
  expect(recordMerge.open()).toBe(false);
});

it('puts focus back on the row a merge was opened from, or on the company kept', () => {
  const panel = document.createElement('div');
  panel.tabIndex = -1;
  document.body.append(panel);
  onTestFinished(() => panel.remove());
  split.panel = panel;
  const set = vi.fn();
  const listed = ['a', 'b', 'x'];
  // A right click on X, one of three selected rows, left the list's focus there.
  const list = {
    items: { get: (id: string) => (listed.includes(id) ? { id } : undefined) },
    focus: { id: () => 'x', set },
  };
  const selection = mergeCandidates([
    company('a'),
    company('b'),
    company('x'),
  ])!;
  const returnFocusToRow = useReturnFocusToRow();

  returnFocusToRow(list, selection)(undefined);
  expect(set).toHaveBeenLastCalledWith('x');
  expect(document.activeElement).toBe(panel);

  panel.blur();
  returnFocusToRow(list, selection)('a');
  expect(set).toHaveBeenLastCalledWith('a');
  expect(document.activeElement).toBe(panel);
});

it('gives the keyboard back to the list even when neither row is in it', () => {
  const panel = document.createElement('div');
  panel.tabIndex = -1;
  document.body.append(panel);
  onTestFinished(() => panel.remove());
  split.panel = panel;
  const set = vi.fn();
  const list = {
    items: { get: () => undefined },
    focus: { id: () => undefined, set },
  };
  const selection = mergeCandidates([company('a')])!;

  useReturnFocusToRow()(list, selection)('elsewhere');

  expect(set).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(panel);
});

it('leaves putting focus back to an opener that does it, not to the menu item that opened the merge', async () => {
  const opener = document.createElement('button');
  const elsewhere = document.createElement('button');
  document.body.append(opener, elsewhere);
  onTestFinished(() => {
    opener.remove();
    elsewhere.remove();
  });
  const selection = mergeCandidates([company('a'), company('b')])!;
  const settle = () => new Promise((resolve) => setTimeout(resolve, 10));

  // Without the opener's own return, the lock puts focus back where it was.
  opener.focus();
  openMerge(selection);
  elsewhere.focus();
  recordMerge.close();
  await settle();
  expect(document.activeElement).toBe(opener);

  opener.focus();
  openMerge(selection, { returnFocus: vi.fn() });
  elsewhere.focus();
  recordMerge.close();
  await settle();
  expect(document.activeElement).toBe(elsewhere);
});

it('puts focus back on the toolbar’s Merge when the dialog closes without a merge', () => {
  const opener = document.createElement('button');
  document.body.append(opener);
  onTestFinished(() => opener.remove());
  const toRow = vi.fn();
  const returnFocus = returnFocusToOpener(opener, toRow);

  returnFocus(undefined);
  expect(document.activeElement).toBe(opener);
  expect(toRow).not.toHaveBeenCalled();

  // A merge clears the selection, so focus goes to the row of the one kept.
  opener.blur();
  returnFocus('a');
  expect(toRow).toHaveBeenLastCalledWith('a');
  expect(document.activeElement).not.toBe(opener);

  // A toolbar gone by the time the dialog closes hands focus to the list.
  opener.remove();
  returnFocus(undefined);
  expect(toRow).toHaveBeenLastCalledWith(undefined);
});
