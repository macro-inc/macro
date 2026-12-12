import '../../../src/index.css';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type {
  RemovalPreview,
  RemovalResult,
  SharedMailbox,
} from '@app/features/crm/core/mailbox-removal';
import { MailboxRemovalSettings } from '@app/features/crm/mailbox-removal-settings';
import { SettingsPage } from '@app/features/settings/primitives';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { DEFAULT_THEMES } from '@theme/constants';
import { applyTheme } from '@theme/utils/themeUtils';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

// `?hold=1` keeps each count pending until "Finish counting" is pressed.
// `?empty=<linkId>` makes that mailbox's count find nothing to remove.
const params = new URLSearchParams(window.location.search);
const hold = params.get('hold') === '1';
const empty = params.get('empty');

const MAILBOXES: SharedMailbox[] = [
  {
    linkId: 'link-priya',
    email: 'priya@northwind.example',
    userId: 'macro|priya@northwind.example',
    sharing: true,
  },
  {
    linkId: 'link-sales',
    email: 'sales@northwind.example',
    userId: 'macro|sales@northwind.example',
    sharing: true,
  },
  {
    linkId: 'link-diego',
    email: 'diego@northwind.example',
    userId: 'macro|diego@northwind.example',
    sharing: false,
  },
];

const COUNTS: Record<string, { companies: number; contacts: number }> = {
  'link-priya': { companies: 12, contacts: 31 },
  'link-sales': { companies: 40, contacts: 118 },
  'link-diego': { companies: 6, contacts: 14 },
};

const query = <T,>(data: T) => ({
  data,
  isPending: false,
  isSuccess: true,
  isLoading: false,
  isError: false,
  refetch: async () => {},
});

function Fixture() {
  const [feedback, setFeedback] = createSignal('');
  const [removed, setRemoved] = createSignal('');
  let finishCounting: (() => void) | undefined;

  async function preview(
    linkId: string
  ): Promise<RemovalResult<RemovalPreview>> {
    if (hold) {
      await new Promise<void>((resolve) => {
        finishCounting = resolve;
      });
    }
    const mailbox = MAILBOXES.find((candidate) => candidate.linkId === linkId);
    if (!mailbox) return { ok: false, refusal: 'unavailable' };
    const counts =
      linkId === empty ? { companies: 0, contacts: 0 } : COUNTS[linkId];
    return {
      ok: true,
      value: {
        mailbox,
        companies: counts.companies,
        contacts: counts.contacts,
        archivedCompanies: 0,
        revision: `revision-${linkId}`,
      },
    };
  }

  const context = {
    userId: () => 'macro|owner@northwind.example',
    isTeamAdmin: () => () => true,
    feedback: {
      success: setFeedback,
      failure: setFeedback,
    },
    createMailboxRemoval: () => ({
      createSharedMailboxes: () => query(MAILBOXES),
      createTrash: () => query([]),
      createTrashRemoval: () => query(null),
      preview,
      remove: async (input: { preview: RemovalPreview }) => {
        setRemoved(input.preview.mailbox.linkId);
        return {
          ok: true as const,
          value: {
            removalId: 'removal-1',
            companies: input.preview.companies,
            contacts: input.preview.contacts,
          },
        };
      },
      restore: async () => ({ ok: false as const, refusal: 'failed' as const }),
    }),
    createCapabilities: () => ({
      role: () => 'owner',
      permissions: () => ({
        editStages: 'admin',
        moveClosedDeals: 'admin',
        deleteRecords: 'admin',
      }),
      isLoading: () => false,
      canEditCrm: () => true,
      canEditStages: () => true,
      canMoveClosedDeals: () => true,
      canDeleteRecords: () => true,
    }),
    createPipelineTrash: () => ({
      query: query([]),
      restore: async () => 'failed' as const,
    }),
  } as unknown as CrmContext;

  return (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <EmailLinksContextProvider>
          <CrmProvider value={context}>
            <div
              class="h-screen w-screen bg-panel text-ink"
              data-feedback={feedback()}
              data-removed={removed()}
            >
              <div class="sr-only">
                <button type="button" onClick={() => finishCounting?.()}>
                  Finish counting
                </button>
              </div>
              <SettingsPage title="CRM">
                <MailboxRemovalSettings onViewRemoval={() => {}} />
              </SettingsPage>
            </div>
          </CrmProvider>
        </EmailLinksContextProvider>
      </UserContextProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  const darkTheme =
    DEFAULT_THEMES.find((theme) => theme.mode === 'dark') ?? DEFAULT_THEMES[0];
  applyTheme(darkTheme.id);
  render(() => <Fixture />, root);
}
