// Every agent-permissions chat card in every state, with no backend, for
// checks and screenshots. `?state=<name>` shows one state alone (the names
// are the `data-fixture` values below); no state shows them all.
// `?theme=light` lights it. What a card asked of the app (answers, applies,
// links to settings) lands in `window.permissionCalls`.
import { CodeExecutionToolCall } from '@app/features/block-agent/component/parts/CodeExecutionToolCall';
import { ToolApprovalPart } from '@app/features/block-agent/component/parts/ToolApprovalPart';
import { ToolApprovalCard } from '@app/features/block-agent/ui/ToolApprovalCard';
import { DeclinedProgramLine } from '@app/features/block-agent/views/PermissionToolParts';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type {
  MessagePart,
  ToolApprovalStatus,
} from '@service-agent-fold/generated/types';
import { createSignal, For, type JSX, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { BlockedByPermissionsCard } from '../../../src/features/agent-permissions/components/blocked-by-permissions-card';
import { PermissionApprovalCard } from '../../../src/features/agent-permissions/components/permission-approval-card';
import {
  PermissionProposalCard,
  type ProposalStatus,
} from '../../../src/features/agent-permissions/components/permission-proposal-card';
import { ShowPermissionsCard } from '../../../src/features/agent-permissions/components/show-permissions-card';
import type {
  ChangePermissionsResult,
  PermissionState,
} from '../../../src/features/agent-permissions/core/model';
import {
  AGENT,
  BLOCKED,
  CHANNELS_PROPOSAL,
  HOLD,
  METHOD_LABELS,
  METHOD_PROPOSAL,
  OWNER,
  SEND_HOLD,
  SHOW,
  SUBAGENT,
  TASKS_PROPOSAL,
} from './fixtures';
import '@fontsource-variable/inter';
import '../../../src/index.css';

declare global {
  interface Window {
    permissionCalls: string[];
  }
}

window.permissionCalls = [];
const record = (call: string) => () => window.permissionCalls.push(call);

const params = new URLSearchParams(location.search);
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme(params.get('theme') === 'light' ? 'Macro Light' : 'Macro Dark');

function approval(options: {
  canApprove: boolean;
  canCancel: boolean;
  subagent?: string;
}) {
  return (
    <PermissionApprovalCard
      agent={AGENT}
      approver={OWNER}
      canApprove={options.canApprove}
      canCancel={options.canCancel}
      methods={HOLD.methods}
      sdk={HOLD.sdk}
      module={HOLD.module}
      subagent={options.subagent}
      onDeny={record('deny')}
      onAllowOnce={record('approve')}
      onAllowInSession={record('approve_and_remember')}
      onCancel={record('cancel')}
      onEditPermissions={record('edit-permissions')}
    />
  );
}

function outcome(status: ToolApprovalStatus, remembered = false) {
  const part: MessagePart = {
    kind: 'tool_approval',
    approvalId: `approval-${status}`,
    serverSlug: 'macro-sdk',
    serverName: 'Macro',
    toolName: 'ExecuteCode',
    arguments: status === 'denied' ? SEND_HOLD : HOLD,
    requestedBy: 'macro|eric@example.com',
    status,
    resolvedBy: status === 'expired' ? null : 'macro|eric@example.com',
    remembered,
  };
  return <ToolApprovalPart part={part} />;
}

/** A proposal whose Apply and Deny change its state, as the live one does. */
function Proposal(props: {
  result: ChangePermissionsResult;
  status?: ProposalStatus;
  canAnswer?: boolean;
  note?: string;
}) {
  const [status, setStatus] = createSignal<ProposalStatus>(
    props.status ?? 'open'
  );
  const apply = (states: PermissionState[]) => {
    window.permissionCalls.push(`apply:${states.join(',')}`);
    setStatus('applied');
  };
  return (
    <PermissionProposalCard
      agent={AGENT}
      proposed={props.result.proposed}
      status={status()}
      note={props.note}
      canAnswer={props.canAnswer ?? true}
      owner={OWNER}
      onApply={apply}
      onDeny={() => {
        window.permissionCalls.push('deny-proposal');
        setStatus('not_changed');
      }}
      onEditPermissions={record('edit-permissions')}
      methodLabel={(method) => METHOD_LABELS[method]}
    />
  );
}

const FIXTURES: { name: string; label: string; render: () => JSX.Element }[] = [
  {
    name: 'approval-approver',
    label: 'Approval · the approver',
    render: () => approval({ canApprove: true, canCancel: true }),
  },
  {
    name: 'approval-waiting',
    label: 'Approval · an editor waiting on the owner',
    render: () => approval({ canApprove: false, canCancel: true }),
  },
  {
    name: 'approval-view-only',
    label: 'Approval · a viewer who can’t cancel',
    render: () => approval({ canApprove: false, canCancel: false }),
  },
  {
    name: 'approval-subagent',
    label: 'Approval · asked by a subagent',
    render: () =>
      approval({ canApprove: true, canCancel: true, subagent: SUBAGENT }),
  },
  {
    name: 'approval-subagent-waiting',
    label: 'Approval · asked by a subagent, an editor waiting on the owner',
    render: () =>
      approval({ canApprove: false, canCancel: true, subagent: SUBAGENT }),
  },
  {
    name: 'held-call-subagent',
    label: 'Held app call · asked by a subagent',
    render: () => (
      <ToolApprovalCard
        action="read your Linear issues"
        standing="use your Linear account"
        ownTurn
        owner={OWNER}
        subagent={SUBAGENT}
        canApprove
        canCancel
        onApprove={record('approve')}
        onApproveAlways={record('approve_and_remember')}
        onDeny={record('deny')}
        onCancel={record('cancel')}
      />
    ),
  },
  {
    name: 'outcome-denied',
    label: 'Answered · Denied',
    render: () => outcome('denied'),
  },
  {
    name: 'outcome-allowed-once',
    label: 'Answered · Allowed once',
    render: () => outcome('approved'),
  },
  {
    name: 'outcome-allowed-session',
    label: 'Answered · Allowed in this session',
    render: () => outcome('approved', true),
  },
  {
    name: 'outcome-cancelled',
    label: 'Answered · Cancelled',
    render: () => outcome('cancelled'),
  },
  {
    name: 'outcome-expired',
    label: 'Answered · Not approved in time',
    render: () => outcome('expired'),
  },
  {
    name: 'blocked',
    label: 'Blocked by permissions',
    render: () => (
      <BlockedByPermissionsCard
        agent={AGENT}
        methods={BLOCKED}
        onEditPermissions={record('edit-permissions')}
      />
    ),
  },
  {
    name: 'declined',
    label: 'Declined program',
    render: () => (
      <DeclinedProgramLine
        permission={{
          status: 'declined',
          reason: 'denied',
          methods: SEND_HOLD.methods,
        }}
      />
    ),
  },
  {
    name: 'program',
    label: 'Program row (sdk + module)',
    render: () => (
      <CodeExecutionToolCall
        common={{
          id: 'call-1',
          label: 'ExecuteCode',
          status: 'completed',
          unsuccessful: false,
          stopped: false,
          trailing: undefined,
        }}
        context={{
          sessionId: 'session-1',
          messageId: 'session-1:1:agent',
          partIndex: 0,
          inFlight: false,
          followedBy: () => false,
        }}
        program={{ sdk: HOLD.sdk, module: HOLD.module }}
        loading={false}
        unavailable={false}
      />
    ),
  },
  {
    name: 'show',
    label: 'ShowPermissions',
    render: () => (
      <ShowPermissionsCard
        agent={AGENT}
        rows={SHOW.rows}
        reason={SHOW.reason}
        onEditPermissions={record('edit-permissions')}
      />
    ),
  },
  {
    name: 'proposal-tasks',
    label: 'ChangePermissions · several changes to one entity',
    render: () => (
      <Proposal result={TASKS_PROPOSAL} note="Read is already allowed." />
    ),
  },
  {
    name: 'proposal-channels',
    label: 'ChangePermissions · one change',
    render: () => <Proposal result={CHANNELS_PROPOSAL} />,
  },
  {
    name: 'proposal-method',
    label: 'ChangePermissions · one method',
    render: () => <Proposal result={METHOD_PROPOSAL} />,
  },
  {
    name: 'proposal-applied',
    label: 'ChangePermissions · applied',
    render: () => <Proposal result={TASKS_PROPOSAL} status="applied" />,
  },
  {
    name: 'proposal-not-owner',
    label: 'ChangePermissions · seen by someone else',
    render: () => <Proposal result={CHANNELS_PROPOSAL} canAnswer={false} />,
  },
  {
    name: 'proposal-not-changed',
    label: 'ChangePermissions · denied',
    render: () => <Proposal result={CHANNELS_PROPOSAL} status="not_changed" />,
  },
];

function App() {
  const only = params.get('state');
  const shown = () =>
    only ? FIXTURES.filter((fixture) => fixture.name === only) : FIXTURES;
  return (
    // The app's stylesheet keeps the page itself from scrolling.
    <div class="h-dvh overflow-y-auto">
      <main class="mx-auto flex max-w-[840px] flex-col gap-8 px-4 py-8">
        <For each={shown()}>
          {(fixture) => (
            <section class="flex flex-col gap-2" data-fixture={fixture.name}>
              <Show when={!only}>
                <h2 class="text-xs font-medium text-ink-muted">
                  {fixture.label}
                </h2>
              </Show>
              {fixture.render()}
            </section>
          )}
        </For>
      </main>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <App />, root);
