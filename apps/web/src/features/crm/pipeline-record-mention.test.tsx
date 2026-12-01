/** @vitest-environment jsdom */
import { cleanup, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { okAsync } from 'neverthrow';
import { For } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { PipelineRecordMentionValue } from './pipeline-record-mention';

const TRACKED = '0190a000-0000-7000-8000-000000000001';
const UNTRACKED = '0190a000-0000-7000-8000-000000000002';

const state = vi.hoisted(() => ({
  previewAccess: false,
  previewCrmPipelineRecords: vi.fn(),
}));
vi.mock('@property/hooks/usePropertyEntityDisplay', () => ({
  usePropertyEntityDisplay: () => ({
    name: () => (state.previewAccess ? 'Own Preview Co' : 'Unknown company'),
    icon: () => null,
    isLoading: () => false,
    hasPreviewAccess: () => state.previewAccess,
  }),
}));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: {
    previewCrmPipelineRecords: state.previewCrmPipelineRecords,
  },
}));

afterEach(() => {
  cleanup();
  state.previewAccess = false;
  state.previewCrmPipelineRecords.mockReset();
});

function renderChips(ids: string[]) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  render(() => (
    <QueryClientProvider client={client}>
      <For each={ids}>
        {(id) => (
          <PipelineRecordMentionValue
            pipelineId="deals"
            id={id}
            entityType="COMPANY"
          />
        )}
      </For>
    </QueryClientProvider>
  ));
}

it('names the records a shared pipeline tracks for a viewer who cannot open them', async () => {
  state.previewCrmPipelineRecords.mockReturnValue(
    okAsync({
      records: [
        { id: TRACKED, name: 'Tracked Co', detail: 'tracked.example.com' },
      ],
    })
  );
  renderChips([TRACKED, UNTRACKED]);

  expect(await screen.findByText('Tracked Co')).toBeTruthy();
  expect(screen.getByText('Unknown company')).toBeTruthy();
  expect(state.previewCrmPipelineRecords).toHaveBeenCalledExactlyOnceWith(
    'deals',
    { recordIds: [TRACKED, UNTRACKED] }
  );
});

it('keeps the record preview of a viewer who can open the record', async () => {
  state.previewAccess = true;
  renderChips([TRACKED]);

  expect(await screen.findByText('Own Preview Co')).toBeTruthy();
  expect(state.previewCrmPipelineRecords).not.toHaveBeenCalled();
});
