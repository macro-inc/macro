// An agent's request in a channel timeline, with no backend: the request's
// live state and the viewer's vault live in memory. The URL picks the kind
// (`kind=approval`), the state (`scenario`), what is asked (`need`), how
// answers go (`answer`) and the theme; the test reads what the card asked of the app from
// `window.calls`.
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { AgentRequestsProvider } from '../context/agent-requests-context';
import type { ApprovalRequestState } from '../core/approval';
import type {
  ApprovalRequestEvent,
  CredentialNeed,
  CredentialRequestEvent,
  CredentialRequestState,
  VaultPickerItem,
} from '../core/request';
import {
  createFakeAgentRequestsContext,
  type FakeAnswer,
  type FakeCalls,
} from '../tests/fake-context';
import { AgentRequestCard } from '../views/agent-request-card';
import { AgentApprovalCard } from '../views/approval-card';
import { MobileAgentRequestCard } from '../views/mobile/agent-request-card';
import { MobileAgentApprovalCard } from '../views/mobile/approval-card';
import '@fontsource-variable/inter';
import '../../../index.css';

declare global {
  interface Window {
    calls: FakeCalls;
  }
}

const params = new URLSearchParams(location.search);
const touch = isTouchDevice();
document.documentElement.dataset.touchDevice = String(touch);
applyTheme(params.get('theme') === 'light' ? 'Macro Light' : 'Macro Dark');

const NOW = Date.parse('2026-12-03T15:00:00Z');
const AGENT = 'macro|research-agent@example.com';
const OWNER = 'macro|dana@example.com';
const MEMBER = 'macro|sam@example.com';
const NAMES: Record<string, string> = {
  [AGENT]: 'Research Agent',
  [OWNER]: 'Dana Whitfield',
  [MEMBER]: 'Sam Ortiz',
};

const need: CredentialNeed = params.get('need') === 'card' ? 'card' : 'login';
const request: CredentialRequestEvent = {
  requestId: 'request-1',
  kind: 'credential',
  need,
  host: need === 'card' ? 'shop.example.com' : 'github.com',
  purpose:
    need === 'card'
      ? 'I need to pay the yearly renewal for the team domain before it lapses on Friday.'
      : 'I need to sign in to open the deploy dashboard and check why last night’s release failed.',
  agentUserId: AGENT,
  expiresAt: '2026-12-04T09:00:00Z',
  addressedTo: [OWNER],
};

function item(
  id: string,
  name: string,
  kind: VaultPickerItem['kind'],
  url: string | null,
  options: { creatorId?: string; canGrantToAgent?: boolean } = {}
): VaultPickerItem {
  return {
    id,
    name,
    kind,
    url,
    favorite: false,
    creatorId: options.creatorId ?? OWNER,
    canGrantToAgent: options.canGrantToAgent ?? true,
  };
}

const VAULT = [
  item('github-deploy', 'GitHub deploy account', 'login', 'https://github.com'),
  item('github-gist', 'Gist bot', 'login', 'https://gist.github.com', {
    creatorId: MEMBER,
    canGrantToAgent: false,
  }),
  item('gitlab', 'GitLab', 'login', 'https://gitlab.com'),
  item('company-card', 'Company card', 'card', null),
  item('travel-card', 'Travel card', 'card', null),
  item('github-key', 'GitHub API token', 'api', 'https://api.github.com'),
];
// `crowded`: more GitHub logins than a picker page holds, so the first page,
// ranked by the site, is all GitHub. Their names sort last, so the page by
// name still reaches the other sites.
const CROWD = params.has('crowded')
  ? Array.from({ length: 120 }, (_, index) =>
      item(
        `github-${index}`,
        `Zeta bot ${index}`,
        'login',
        'https://github.com'
      )
    )
  : [];

const base: CredentialRequestState = {
  requestId: 'request-1',
  status: 'open',
  answeredBy: null,
  answeredAt: null,
  expiresAt: request.expiresAt,
  itemId: null,
  canAnswer: true,
};
const scenario = params.get('scenario') ?? 'owner';
const STATES: Record<string, CredentialRequestState> = {
  owner: base,
  member: { ...base, canAnswer: false },
  answered: {
    ...base,
    status: 'answered',
    answeredBy: OWNER,
    answeredAt: '2026-12-03T14:20:00Z',
    itemId: need === 'card' ? 'company-card' : 'github-deploy',
    canAnswer: false,
  },
  review: { ...base, status: 'pending_review', canAnswer: false },
  declined: {
    ...base,
    status: 'declined',
    answeredBy: OWNER,
    answeredAt: '2026-12-03T14:20:00Z',
    canAnswer: false,
  },
  // Still open on the server; its time ran out an hour ago.
  expired: { ...base, expiresAt: '2026-12-03T14:00:00Z' },
};
// `kind=approval`: the agent asks to pay, with a screenshot of the checkout
// (`screenshot=none` leaves it out).
const approvalRequest: ApprovalRequestEvent = {
  requestId: 'approval-1',
  kind: 'approval',
  danger: 'payment',
  screenshot:
    params.get('screenshot') === 'none'
      ? null
      : { fileId: 'checkout-shot', width: 1280, height: 800 },
  purpose:
    'The domain renewal is in the cart at $120 for a year. Pay with the company card now?',
  agentUserId: AGENT,
  expiresAt: '2026-12-03T16:00:00Z',
  addressedTo: [OWNER],
};
const CHECKOUT = `data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="800" viewBox="0 0 1280 800"><rect width="1280" height="800" fill="#f4f4f5"/><rect x="0" y="0" width="1280" height="72" fill="#18181b"/><text x="40" y="46" font-family="sans-serif" font-size="28" fill="#fafafa">Registrar · Checkout</text><rect x="80" y="130" width="720" height="560" rx="16" fill="#ffffff" stroke="#e4e4e7"/><text x="120" y="200" font-family="sans-serif" font-size="32" fill="#18181b">team-domain.example</text><text x="120" y="250" font-family="sans-serif" font-size="24" fill="#52525b">Renewal · 1 year</text><text x="680" y="250" font-family="sans-serif" font-size="28" fill="#18181b" text-anchor="end">$120.00</text><rect x="860" y="130" width="340" height="300" rx="16" fill="#ffffff" stroke="#e4e4e7"/><text x="900" y="200" font-family="sans-serif" font-size="24" fill="#52525b">Total</text><text x="900" y="250" font-family="sans-serif" font-size="40" fill="#18181b">$120.00</text><rect x="900" y="330" width="260" height="64" rx="12" fill="#2563eb"/><text x="1030" y="372" font-family="sans-serif" font-size="24" fill="#ffffff" text-anchor="middle">Pay now</text></svg>'
)}`;
const approvalBase: ApprovalRequestState = {
  requestId: 'approval-1',
  status: 'open',
  answeredBy: null,
  answeredAt: null,
  expiresAt: approvalRequest.expiresAt,
  canAnswer: true,
};
const APPROVAL_STATES: Record<string, ApprovalRequestState> = {
  owner: approvalBase,
  member: { ...approvalBase, canAnswer: false },
  approved: {
    ...approvalBase,
    status: 'approved',
    answeredBy: OWNER,
    answeredAt: '2026-12-03T14:20:00Z',
    canAnswer: false,
  },
  declined: {
    ...approvalBase,
    status: 'declined',
    answeredBy: OWNER,
    answeredAt: '2026-12-03T14:20:00Z',
    canAnswer: false,
  },
  expired: { ...approvalBase, expiresAt: '2026-12-03T14:00:00Z' },
};
const approval = params.get('kind') === 'approval';

const answer = params.get('answer');
const answerAs: FakeAnswer =
  answer === 'review' || answer === 'forbidden' ? answer : 'share';

const { context, calls } = createFakeAgentRequestsContext({
  states: [STATES[scenario] ?? base],
  approvals: [APPROVAL_STATES[scenario] ?? approvalBase],
  screenshots: { 'checkout-shot': CHECKOUT },
  items: [...CROWD, ...VAULT],
  answerAs,
  viewer: OWNER,
  names: NAMES,
  now: NOW,
});
window.calls = calls;

const MESSAGES = [
  {
    name: 'Dana Whitfield',
    text: 'Can someone look at why the release failed last night?',
  },
  { name: 'Research Agent', text: 'On it. I’ll check the deploy dashboard.' },
];

function Message(props: { name: string; text: string }) {
  return (
    <div class="flex gap-2 py-1.5 pl-(--message-padding-x) pr-2 text-sm">
      <span class="flex size-8 shrink-0 items-center justify-center rounded-full bg-ink-extra-muted text-xs font-semibold text-panel">
        {props.name.slice(0, 1)}
      </span>
      <div class="min-w-0">
        <p class="font-medium text-ink">{props.name}</p>
        <p class="text-ink-muted">{props.text}</p>
      </div>
    </div>
  );
}

function Fixture() {
  return (
    <AgentRequestsProvider value={context}>
      <main
        class="mx-auto flex max-w-3xl flex-col py-4 [--message-padding-x:12px] [--user-icon-width:32px]"
        data-timeline
      >
        <For each={MESSAGES}>{(message) => <Message {...message} />}</For>
        <Show
          when={approval}
          fallback={
            <Show
              when={touch}
              fallback={
                <AgentRequestCard eventId="event-1" request={request} />
              }
            >
              <MobileAgentRequestCard eventId="event-1" request={request} />
            </Show>
          }
        >
          <Show
            when={touch}
            fallback={
              <AgentApprovalCard eventId="event-1" request={approvalRequest} />
            }
          >
            <MobileAgentApprovalCard
              eventId="event-1"
              request={approvalRequest}
            />
          </Show>
        </Show>
        <Message name="Sam Ortiz" text="Thanks, I’ll keep an eye on it." />
      </main>
    </AgentRequestsProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
