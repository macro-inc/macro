import { t } from '@app/lib/i18n';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { Button, Card } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { MethodInfo } from '../core/model';
import { RichText } from './rich-text';
import { WhatWillRun } from './what-will-run';
import { allowQuestion, wantsTo } from './wording';

export type PermissionApprovalCardProps = {
  /** The agent's name, e.g. `Macro`. */
  agent: string;
  /** Who answers: the session owner. */
  approver: string;
  /** The viewer is the approver. */
  canApprove: boolean;
  /** The viewer may withdraw the request (edit access). */
  canCancel: boolean;
  /** The methods set to ask that the program calls. */
  methods: readonly MethodInfo[];
  sdk: string;
  module?: string;
  /** The title of the subagent run that asked, when a subagent did. */
  subagent?: string;
  /** An answer is on the wire. */
  disabled?: boolean;
  onDeny: () => void;
  onAllowOnce: () => void;
  onAllowInSession: () => void;
  onCancel: () => void;
  /** Absent when the viewer can't reach the agent's settings. */
  onEditPermissions?: () => void;
};

/**
 * A program held because SDK methods it calls are set to Ask (design 20).
 * The approver allows it once, for the rest of the session, or denies it;
 * everyone else sees whom it waits for and may cancel the request.
 */
export function PermissionApprovalCard(props: PermissionApprovalCardProps) {
  return (
    <Card
      variant="filled"
      depth={3}
      role="region"
      aria-label={t('agentPermissionsChat.approvalLabel')}
      class="overflow-hidden text-ink"
      data-permission-approval={props.canApprove ? 'approver' : 'waiting'}
    >
      <Show when={props.canApprove} fallback={<WaitingBody {...props} />}>
        <ApproverBody {...props} />
      </Show>
    </Card>
  );
}

function ApproverBody(props: PermissionApprovalCardProps) {
  const [open, setOpen] = createSignal(false);
  return (
    <>
      <Card.Header class="gap-2 px-4 pt-4 pb-1">
        <FromSubagent title={props.subagent} />
        <p class="text-base leading-5 [overflow-wrap:anywhere]">
          <RichText segments={allowQuestion(props.agent, props.methods)} />
        </p>
        <Button
          type="button"
          variant="ghost"
          size="xs"
          class="-ml-2 self-start"
          aria-expanded={open()}
          onClick={() => setOpen((value) => !value)}
        >
          {t('agentPermissionsChat.whatWillRun')}
          <CaretRightIcon
            aria-hidden="true"
            class="size-3 shrink-0 transition-transform motion-reduce:transition-none"
            classList={{ 'rotate-90': open() }}
          />
        </Button>
        <Show when={open()}>
          <WhatWillRun
            methods={props.methods}
            sdk={props.sdk}
            module={props.module}
          />
        </Show>
      </Card.Header>
      <Card.Footer class="border-0 px-4 pt-1 pb-3">
        <Card.Actions class="-ml-2">
          <Button
            type="button"
            size="md"
            variant="ghost"
            disabled={props.disabled}
            onClick={() => props.onDeny()}
          >
            {t('agentPermissionsChat.deny')}
          </Button>
          <Show when={props.onEditPermissions}>
            {(onEdit) => (
              <Button
                type="button"
                size="md"
                variant="ghost"
                onClick={() => onEdit()()}
              >
                {t('agentPermissionsChat.editPermissions')}
              </Button>
            )}
          </Show>
        </Card.Actions>
        <Card.Actions class="ml-auto">
          <Button
            type="button"
            size="md"
            variant="ghost"
            disabled={props.disabled}
            onClick={() => props.onAllowOnce()}
          >
            {t('agentPermissionsChat.allowOnce')}
          </Button>
          <Button
            type="button"
            size="md"
            variant="secondary"
            disabled={props.disabled}
            onClick={() => props.onAllowInSession()}
          >
            {t('agentPermissionsChat.allowInSession')}
          </Button>
        </Card.Actions>
      </Card.Footer>
    </>
  );
}

function WaitingBody(props: PermissionApprovalCardProps) {
  return (
    <>
      <Card.Header class="gap-2 px-4 pt-4 pb-1">
        <FromSubagent title={props.subagent} />
        <Card.Title class="text-base leading-5">
          {t('agentPermissionsChat.waitingFor', { name: props.approver })}
        </Card.Title>
        <Card.Description class="leading-5 [overflow-wrap:anywhere]">
          {wantsTo(props.agent, props.approver, props.methods)}
        </Card.Description>
      </Card.Header>
      <Show when={props.canCancel}>
        <Card.Footer class="justify-end border-0 px-4 pt-0 pb-3">
          <Button
            type="button"
            size="md"
            variant="ghost"
            disabled={props.disabled}
            onClick={() => props.onCancel()}
          >
            {t('agentPermissionsChat.cancelRequest')}
          </Button>
        </Card.Footer>
      </Show>
    </>
  );
}

/** Which subagent asked: its run is hidden, so the card names it. */
function FromSubagent(props: { title?: string }) {
  return (
    <Show when={props.title}>
      {(title) => (
        <p
          class="text-xs leading-4 text-ink-muted [overflow-wrap:anywhere]"
          data-permission-subagent
        >
          {t('agentPermissionsChat.fromSubagent', { title: title() })}
        </p>
      )}
    </Show>
  );
}
