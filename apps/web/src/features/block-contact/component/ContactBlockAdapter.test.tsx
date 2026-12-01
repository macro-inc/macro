import type { ParamsState } from '@core/component/ParamsProvider';
import { createMethodRegistration } from '@core/orchestrator';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import type { ParentProps } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, expect, it, vi } from 'vitest';
import { ContactBlockAdapter } from './ContactBlockAdapter';

type GoTo = (params: Record<string, string>) => void;

const entry = vi.hoisted(() => ({
  blockId: 'contact-1',
  state: {} as Record<string, unknown>,
  captors: new Map<string, () => unknown>(),
  replace: vi.fn(),
  navigate: vi.fn(),
  comment: undefined as string | undefined,
  link: { section: '' },
  setLink: vi.fn(),
  record: { commentId: '', seek: '' },
}));

vi.mock('@app/lib/split-router', () => ({
  createSearchParams: (definition: { namespace: string }) =>
    definition.namespace === 'crm-record'
      ? [entry.record, vi.fn()]
      : [entry.link, entry.setLink],
}));
vi.mock('@app/features/crm/crm-route', () => ({
  crmRecordSearch: { namespace: 'crm-record' },
}));

vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: {
      replace: entry.replace,
      currentEntryState: () => entry.state,
      captureEntryState: () => {
        for (const [key, capture] of entry.captors)
          entry.state[key] = capture();
      },
      registerEntryStateCaptor: (key: string, capture: () => unknown) => {
        entry.captors.set(key, capture);
        return () => entry.captors.delete(key);
      },
    },
  }),
}));
vi.mock('@app/features/crm/crm-contact', () => ({
  Contact: (props: {
    section: string;
    onMerged?: (survivorId: string) => void;
  }) => (
    <>
      <p>Showing {props.section}</p>
      <button type="button" onClick={() => props.onMerged?.('contact-9')}>
        Merged
      </button>
    </>
  ),
  ContactTabs: (props: { onChange: (section: string) => void }) => (
    <button type="button" onClick={() => props.onChange('files')}>
      Files
    </button>
  ),
  ContactRecordActions: () => null,
  ContactVisibilityButton: () => null,
}));
vi.mock('@app/features/crm/crm-merged-record', () => ({
  useOpenMergedRecord: (
    open: (survivor: { type: string; id: string }) => void
  ) => open,
}));
vi.mock('@app/features/crm/crm-link', () => ({
  CrmCopyLinkButton: () => null,
}));
vi.mock('@components/app/HeaderActionGroup', () => ({
  HeaderActionGroup: (props: ParentProps) => props.children,
}));
vi.mock('@components/app/split-layout/components/CollapsibleItem', () => ({
  CollapsibleHeaderItem: (props: {
    children: (collapsed: () => boolean) => unknown;
  }) => props.children(() => false),
}));
vi.mock('@components/app/split-layout/components/HeaderIsland', () => ({
  HeaderIsland: (props: ParentProps) => props.children,
}));
vi.mock('@components/app/split-layout/components/SplitHeader', () => ({
  SplitHeaderLeft: (props: ParentProps) => props.children,
  SplitHeaderRight: (props: ParentProps) => props.children,
}));
vi.mock('@core/block', () => ({ useBlockId: () => entry.blockId }));
vi.mock('@core/component/ParamsProvider', async (importOriginal) => {
  const real =
    await importOriginal<typeof import('@core/component/ParamsProvider')>();
  return {
    ...real,
    createParamsState: () => {
      const state = real.createParamsState();
      return {
        ...state,
        navigate: (params: Record<string, string>) => {
          entry.navigate(params);
          state.navigate(params);
        },
      };
    },
    ParamsProvider: (props: ParentProps) => props.children,
    // The block's own navigation, else the URL's bare `comment_id`.
    useResolvedParam: (state: ParamsState, param: string) => () =>
      state.getParam(param)() ?? entry.comment,
  };
});
vi.mock('@core/orchestrator', () => ({ createMethodRegistration: vi.fn() }));
vi.mock('@core/signal/load', () => ({ blockHandleSignal: { get: vi.fn() } }));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => true,
}));

afterEach(() => {
  cleanup();
  entry.state = {};
  entry.captors.clear();
  entry.blockId = 'contact-1';
  entry.replace.mockReset();
  entry.navigate.mockReset();
  entry.comment = undefined;
  entry.link = { section: '' };
  entry.setLink.mockReset();
  entry.record = { commentId: '', seek: '' };
});

it('shows the Discussion message a Customers record link names', () => {
  // A phone opens the link on the contact's page with the link's search.
  entry.record = { commentId: 'message-1', seek: 'seek-1' };
  render(() => <ContactBlockAdapter />);
  expect(entry.navigate).toHaveBeenCalledExactlyOnceWith({
    comment_id: 'message-1',
  });
});

it('scrolls to the message again for each new link to it', () => {
  const [record, setRecord] = createStore({
    commentId: 'message-1',
    seek: 'seek-1',
  });
  entry.record = record;
  render(() => <ContactBlockAdapter />);
  setRecord({ seek: 'seek-2' });
  expect(entry.navigate).toHaveBeenCalledTimes(2);
  expect(entry.navigate).toHaveBeenLastCalledWith({ comment_id: 'message-1' });
});

it('shows the message an in-place open hands it once when its link names it too', () => {
  // The contact that stays mounts with the message it was handed and the
  // link's search.
  entry.record = { commentId: 'message-1', seek: 'seek-1' };
  render(() => <ContactBlockAdapter comment_id="message-1" />);
  expect(entry.navigate).toHaveBeenCalledExactlyOnceWith({
    comment_id: 'message-1',
  });
});

it('brings Overview back for a message a link asks for once the page is open', () => {
  const [record, setRecord] = createStore({ commentId: '', seek: '' });
  entry.record = record;
  render(() => <ContactBlockAdapter />);
  fireEvent.click(screen.getByRole('button', { name: 'Files' }));
  expect(screen.getByText('Showing files')).toBeTruthy();

  setRecord({ commentId: 'message-1', seek: 'seek-1' });
  expect(screen.getByText('Showing overview')).toBeTruthy();
  expect(entry.navigate).toHaveBeenLastCalledWith({ comment_id: 'message-1' });
});

it('brings Overview back for a message handed to the open page', () => {
  render(() => <ContactBlockAdapter />);
  fireEvent.click(screen.getByRole('button', { name: 'Files' }));
  const [, methods] = vi.mocked(createMethodRegistration).mock.calls.at(-1)!;
  const goTo = (methods as { goToLocationFromParams: GoTo })
    .goToLocationFromParams;

  goTo({ other: 'value' });
  expect(screen.getByText('Showing files')).toBeTruthy();
  expect(entry.navigate).toHaveBeenLastCalledWith({ other: 'value' });

  goTo({ comment_id: 'message-2' });
  expect(screen.getByText('Showing overview')).toBeTruthy();
  expect(entry.navigate).toHaveBeenLastCalledWith({ comment_id: 'message-2' });
});

it('keeps the section Back restores when its URL still names a message', () => {
  entry.state = { 'crm.recordSection:contact:contact-1': 'files' };
  entry.record = { commentId: 'message-1', seek: 'seek-1' };
  render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing files')).toBeTruthy();
  expect(entry.navigate).toHaveBeenCalledExactlyOnceWith({
    comment_id: 'message-1',
  });
});

it('opens the contact a merged one went into on the message its link names', () => {
  entry.record = { commentId: 'message-1', seek: 'seek-1' };
  render(() => <ContactBlockAdapter />);
  fireEvent.click(screen.getByRole('button', { name: 'Merged' }));
  expect(entry.replace).toHaveBeenCalledExactlyOnceWith({
    next: {
      type: 'contact',
      id: 'contact-9',
      state: { 'crm.recordSection:contact:contact-9': 'overview' },
      params: { comment_id: 'message-1' },
    },
    mergeHistory: true,
  });
});

it('shows the contact a merged one went into in place of it', () => {
  render(() => <ContactBlockAdapter />);
  fireEvent.click(screen.getByRole('button', { name: 'Merged' }));
  expect(entry.replace).toHaveBeenCalledExactlyOnceWith({
    next: {
      type: 'contact',
      id: 'contact-9',
      state: { 'crm.recordSection:contact:contact-9': 'overview' },
    },
    mergeHistory: true,
  });
});

it('opens the contact a merged one went into on its section and Discussion message', () => {
  const merged = render(() => <ContactBlockAdapter />);
  fireEvent.click(screen.getByRole('button', { name: 'Files' }));
  entry.comment = 'message-1';
  fireEvent.click(screen.getByRole('button', { name: 'Merged' }));
  expect(entry.replace).toHaveBeenCalledExactlyOnceWith({
    next: {
      type: 'contact',
      id: 'contact-9',
      state: { 'crm.recordSection:contact:contact-9': 'files' },
      params: { comment_id: 'message-1' },
    },
    mergeHistory: true,
  });

  // The split mounts the contact that stays with what it was handed.
  const [{ next }] = entry.replace.mock.calls[0]!;
  merged.unmount();
  entry.blockId = 'contact-9';
  entry.state = next.state;
  render(() => <ContactBlockAdapter {...next.params} />);
  expect(screen.getByText('Showing files')).toBeTruthy();
  expect(entry.navigate).toHaveBeenCalledWith({ comment_id: 'message-1' });
});

it('returns to the chosen section when Back comes back to the contact', () => {
  const first = render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing overview')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Files' }));
  expect(screen.getByText('Showing files')).toBeTruthy();

  // A file opened from the section swaps the block out without a leave
  // guard, so nothing captures the entry on the way out.
  first.unmount();

  render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing files')).toBeTruthy();
});

it('opens another contact previewed in the same entry on its overview', () => {
  const first = render(() => <ContactBlockAdapter />);
  fireEvent.click(screen.getByRole('button', { name: 'Files' }));
  first.unmount();

  entry.blockId = 'contact-2';
  render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing overview')).toBeTruthy();
});

it('opens a contact on its overview when its entry holds no section', () => {
  render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing overview')).toBeTruthy();
});

it('opens on the section a link names, once, then takes it out of the URL', () => {
  entry.link = { section: 'tasks' };
  render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing tasks')).toBeTruthy();
  expect(entry.setLink).toHaveBeenCalledExactlyOnceWith(
    { section: '' },
    { history: 'replace' }
  );
});

it('opens on its overview when a link names a company-only section', () => {
  entry.link = { section: 'team' };
  render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing overview')).toBeTruthy();
});

it('opens on its overview when a link names a company-only section over a kept one', () => {
  entry.state = { 'crm.recordSection:contact:contact-1': 'tasks' };
  entry.link = { section: 'team' };
  render(() => <ContactBlockAdapter />);
  expect(screen.getByText('Showing overview')).toBeTruthy();
});
