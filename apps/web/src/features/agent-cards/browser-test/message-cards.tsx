import '@app/index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { EntityIcon } from '@core/component/EntityIcon';
import { MagicChipView } from '@core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipView';
import type { ResultError } from '@core/util/result';
import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import { pullRequestMentionKeys } from '@queries/storage/keys';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { Item } from '@ui';
import { err, ok } from 'neverthrow';
import { createSignal, type JSX, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CardActions } from '../card-actions';
import { EmailThreadCardView } from '../components/email-thread-card';
import { EventCardView } from '../components/event-card';
import { PullRequestCard } from '../components/pull-request-card';
import { ReferenceCardView } from '../components/reference-card';
import { RoutineCardView } from '../components/routine-card';
import {
  type MessageCardsHost,
  MessageCardsProvider,
} from '../context/message-cards';
import {
  type AgentMailFetch,
  createAgentMailSnapshotSource,
} from '../queries/agent-mail';
import { MessageEntityCard } from '../views/message-card';

// Every card an agent posts in a DM, in every state, with no backend: the
// agent mail cards go through the real router, container and snapshot
// adapter over a fake fetch; the others render their views from stand-in
// values. `?role=member` drops the viewer's team admin rights.
const params = new URLSearchParams(location.search);
applyTheme(
  matchMedia('(prefers-color-scheme: dark)').matches
    ? 'Macro Dark'
    : 'Macro Light'
);
document.documentElement.dataset.touchDevice = String(
  matchMedia('(pointer: coarse)').matches
);
const isAdmin = params.get('role') !== 'member';

const AGENT = 'Atlas';
const NOW = new Date();
const minutesAgo = (minutes: number) =>
  new Date(NOW.getTime() - minutes * 60_000).toISOString();

const PR_OPEN = 'https://github.com/acme/widgets/pull/42';
const PR_MERGED = 'https://github.com/acme/widgets/pull/41';

function pullRequest(
  number: number,
  metadata: Record<string, unknown>
): ForeignEntity {
  return {
    id: `pr-${number}`,
    foreignEntityId: `acme/widgets/pull/${number}`,
    foreignEntitySource: 'github_pull_request',
    metadata,
    storedForAuthEntity: 'team',
    storedForId: 'team-1',
    createdAt: minutesAgo(600),
    updatedAt: minutesAgo(5),
  };
}

function failure(code: BaseFetchErrorCode): ResultError<BaseFetchErrorCode> {
  return Object.assign(new Error(code), { code });
}

const SNAPSHOTS: Record<string, unknown> = {
  invoice: {
    subject: 'Invoice 1042 for November',
    from: 'Billing <billing@vendor.example>',
    to: ['atlas@agents.example', 'finance@team.example'],
    date: minutesAgo(12),
    excerpt:
      'Hi, your invoice for November is attached. Payment is due within 30 days of the invoice date. Reply to this email if anything looks off and we will sort it out.',
    attachmentCount: 2,
  },
  welcome: {
    subject: 'Welcome to the vendor portal',
    from: 'Vendor <hello@vendor.example>',
    to: ['atlas@agents.example'],
    date: minutesAgo(60 * 30),
    excerpt: 'Your account is ready. Sign in any time to see your orders.',
    attachmentCount: 0,
  },
  malformed: { subject: 'Only a subject', to: 'not a list' },
};

let failedOnce = false;

// The snapshot endpoint, answered from memory: `missing` is not found,
// `flaky` fails once, `pending` never answers.
const fakeFetch: AgentMailFetch = (path) => {
  const id = decodeURIComponent(path.split('/').at(-1) ?? '');
  if (id === 'pending') return new Promise(() => {});
  if (id === 'missing') return Promise.resolve(err([failure('NOT_FOUND')]));
  if (id === 'flaky' && !failedOnce) {
    failedOnce = true;
    return Promise.resolve(err([failure('SERVER_ERROR')]));
  }
  const body = id === 'flaky' ? SNAPSHOTS.welcome : SNAPSHOTS[id];
  return Promise.resolve(
    body ? ok(body as Record<string, unknown>) : err([failure('NOT_FOUND')])
  );
};

function Message(props: {
  case: string;
  sender: string;
  text?: string;
  children: JSX.Element;
}) {
  return (
    <article
      data-case={props.case}
      class="flex flex-col gap-1 px-4 py-3 touch:px-4"
    >
      <span class="text-sm font-semibold text-ink">{props.sender}</span>
      <Show when={props.text}>
        <p class="text-base text-ink">{props.text}</p>
      </Show>
      {props.children}
    </article>
  );
}

function Fixture() {
  const client = new QueryClient({
    defaultOptions: {
      queries: { staleTime: Number.POSITIVE_INFINITY, retry: false },
    },
  });
  client.setQueryData(
    pullRequestMentionKeys.byGithubKey('acme/widgets/pull/42').queryKey,
    pullRequest(42, {
      name: 'Add retries to the sync worker',
      status: 'open',
      additions: 120,
      deletions: 14,
    })
  );
  client.setQueryData(
    pullRequestMentionKeys.byGithubKey('acme/widgets/pull/41').queryKey,
    pullRequest(41, {
      name: 'Fix the invoice export',
      status: 'merged',
      additions: 8,
      deletions: 3,
    })
  );

  const [composer, setComposer] = createSignal('');
  const [mailPaneOpen, setMailPaneOpen] = createSignal(false);
  const host: MessageCardsHost = {
    agentMail: createAgentMailSnapshotSource(fakeFetch),
    mailboxAgent: () => ({
      name: AGENT,
      openMailbox: isAdmin ? () => setMailPaneOpen(true) : undefined,
    }),
    draftMessage: (text) => setComposer((current) => current + text),
  };

  const openAction = [
    { id: 'open', label: 'Open', onSelect: () => {} },
  ] as const;

  return (
    <QueryClientProvider client={client}>
      <MessageCardsProvider value={host}>
        {/* The app's root does not scroll; the conversation does, as in a DM. */}
        <main class="flex h-dvh flex-col bg-page text-ink">
          <header class="flex-none border-b border-edge-muted px-4 py-3 font-semibold">
            {AGENT}
            <Show when={mailPaneOpen()}>
              <span data-mail-pane-open class="ml-3 text-sm text-ink-muted">
                Mail pane open
              </span>
            </Show>
          </header>
          <div class="min-h-0 flex-1 overflow-y-auto">
            <div class="mx-auto flex w-full max-w-3xl flex-col">
              <Message case="event" sender={AGENT} text="Booked it:">
                <EventCardView
                  day={new Date(NOW.getTime() + 86_400_000)}
                  title="Design review"
                  meta="Tomorrow 2 – 3 PM · Room 4"
                  onOpen={() => {}}
                  placement="message"
                />
              </Message>
              <Message case="event-unavailable" sender={AGENT}>
                <EventCardView
                  title="Event"
                  meta="Event · Not on your calendar"
                  muted
                  placement="message"
                />
              </Message>
              <Message case="routine" sender={AGENT}>
                <RoutineCardView
                  name="Weekly cost report"
                  state="active"
                  schedule="Mondays at 8:00 AM"
                  nextRun="Mon at 8:00 AM"
                  onOpen={() => {}}
                  onToggle={() => {}}
                  onRunNow={() => {}}
                  placement="message"
                />
              </Message>
              <Message case="agent-session-running" sender={AGENT}>
                <div class="w-full max-w-xl">
                  <MagicChipView
                    agentSessionId="session-running"
                    header={{ agent: 'Macro Agent', model: 'Opus' }}
                    presentation={{
                      kind: 'working',
                      activity: {
                        label: 'Reading the invoice',
                        busy: true,
                        tone: 'tool',
                      },
                    }}
                    onOpen={() => {}}
                  />
                </div>
              </Message>
              <Message case="agent-session-done" sender={AGENT}>
                <div class="w-full max-w-xl">
                  <MagicChipView
                    agentSessionId="session-done"
                    header={{ agent: 'Macro Agent', model: 'Opus' }}
                    presentation={{
                      kind: 'settled',
                      markdown: 'Filed the invoice and paid it.',
                    }}
                    onOpen={() => {}}
                  />
                </div>
              </Message>
              <Message case="pr-open" sender={AGENT}>
                <PullRequestCard url={PR_OPEN} />
              </Message>
              <Message case="pr-merged" sender={AGENT}>
                <PullRequestCard url={PR_MERGED} />
              </Message>
              <Message case="task" sender={AGENT}>
                <ReferenceCardView
                  media={
                    <Item.Media class="self-center">
                      <EntityIcon targetType="task" size="sm" />
                    </Item.Media>
                  }
                  title="Pay invoice 1042"
                  meta="Task · Due Friday"
                  onOpen={() => {}}
                />
              </Message>
              <Message case="reference" sender={AGENT}>
                <ReferenceCardView
                  media={
                    <Item.Media class="self-center">
                      <EntityIcon targetType="md" size="sm" />
                    </Item.Media>
                  }
                  title="Q4 vendor notes"
                  meta="Document · Updated Nov 28"
                  onOpen={() => {}}
                />
              </Message>
              <Message case="email-thread-access" sender={AGENT}>
                <EmailThreadCardView
                  state={{
                    kind: 'loaded',
                    summary: {
                      subject: 'Re: Q4 vendor contract',
                      participants: ['Grace Hopper', 'Ada Lovelace', 'Finance'],
                      lastMessageAt: new Date(minutesAgo(45)),
                      excerpt:
                        'Thanks, the signed copy is attached. Let us know when the purchase order is raised so we can schedule delivery for the first week of January.',
                    },
                  }}
                  actions={
                    <CardActions
                      actions={openAction}
                      title="Re: Q4 vendor contract"
                    />
                  }
                />
              </Message>
              <Message case="email-thread-no-access" sender={AGENT}>
                <EmailThreadCardView state={{ kind: 'unavailable' }} />
              </Message>
              <Message case="agent-mail-attachments" sender={AGENT}>
                <MessageEntityCard
                  route={{ kind: 'agent-mail', snapshotId: 'invoice' }}
                />
              </Message>
              <Message case="agent-mail-plain" sender={AGENT}>
                <MessageEntityCard
                  route={{ kind: 'agent-mail', snapshotId: 'welcome' }}
                />
              </Message>
              <Message case="agent-mail-loading" sender={AGENT}>
                <MessageEntityCard
                  route={{ kind: 'agent-mail', snapshotId: 'pending' }}
                />
              </Message>
              <Message case="agent-mail-malformed" sender={AGENT}>
                <MessageEntityCard
                  route={{ kind: 'agent-mail', snapshotId: 'malformed' }}
                />
              </Message>
              <Message case="agent-mail-missing" sender={AGENT}>
                <MessageEntityCard
                  route={{ kind: 'agent-mail', snapshotId: 'missing' }}
                />
              </Message>
              <Message case="agent-mail-failed" sender={AGENT}>
                <MessageEntityCard
                  route={{ kind: 'agent-mail', snapshotId: 'flaky' }}
                />
              </Message>
            </div>
          </div>
          <footer class="flex-none border-t border-edge-muted bg-page p-3">
            <textarea
              data-composer
              aria-label={`Message ${AGENT}`}
              class="w-full rounded-lg border border-edge-muted bg-transparent p-2 text-sm"
              value={composer()}
              onInput={(event) => setComposer(event.currentTarget.value)}
            />
          </footer>
        </main>
      </MessageCardsProvider>
    </QueryClientProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
