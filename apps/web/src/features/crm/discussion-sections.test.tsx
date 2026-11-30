import { render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { PipelineEntryRecord } from './core/pipeline-entry';

const entry = vi.hoisted(() => ({
  cardsLoading: (() => false) as () => boolean,
  records: [] as PipelineEntryRecord[],
}));

vi.mock('./context/crm-context', () => ({
  useCrmContext: () => ({
    userId: () => 'user-1',
    createPipelineEntriesLoading: (record: () => PipelineEntryRecord) => {
      entry.records.push(record());
      return entry.cardsLoading;
    },
  }),
}));
vi.mock('@core/messages/EntityDiscussion', () => ({
  EntityDiscussion: (props: { scrollReady?: boolean }) => (
    <div
      data-testid="discussion"
      data-scroll-ready={String(props.scrollReady)}
    />
  ),
}));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));
vi.mock('@app/components/discussion/mobile-discussion', () => ({
  MobileDiscussion: () => null,
}));

const { ContactDiscussionSection } = await import(
  './views/contact-discussion-section'
);
const { CompanyDiscussionSection } = await import(
  './company-discussion-section'
);

afterEach(() => {
  entry.cardsLoading = () => false;
  entry.records = [];
});

const scrollReady = () =>
  screen.getByTestId('discussion').getAttribute('data-scroll-ready');

describe('record Discussion sections', () => {
  it("holds a contact's linked-message scroll until the header and Pipelines card have loaded", () => {
    const [headerReady, setHeaderReady] = createSignal(false);
    const [cardsLoading, setCardsLoading] = createSignal(true);
    entry.cardsLoading = cardsLoading;
    render(() => (
      <ContactDiscussionSection
        contactId="contact-1"
        headerReady={headerReady()}
      />
    ));

    expect(entry.records).toEqual([{ type: 'contact', id: 'contact-1' }]);
    expect(scrollReady()).toBe('false');
    setHeaderReady(true);
    expect(scrollReady()).toBe('false');
    setCardsLoading(false);
    expect(scrollReady()).toBe('true');
  });

  it("holds a company's linked-message scroll until the header and Pipelines card have loaded", () => {
    const [headerReady, setHeaderReady] = createSignal(false);
    const [cardsLoading, setCardsLoading] = createSignal(true);
    entry.cardsLoading = cardsLoading;
    render(() => (
      <CompanyDiscussionSection
        companyId="company-1"
        headerReady={headerReady()}
      />
    ));

    expect(entry.records).toEqual([{ type: 'company', id: 'company-1' }]);
    expect(scrollReady()).toBe('false');
    setCardsLoading(false);
    expect(scrollReady()).toBe('false');
    setHeaderReady(true);
    expect(scrollReady()).toBe('true');
  });
});
