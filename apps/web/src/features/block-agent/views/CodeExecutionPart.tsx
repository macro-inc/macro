import { BlockedPermissionsNotice } from '@app/features/agent-permissions';
import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import { createEffect, Match, on, Suspense, Switch } from 'solid-js';
import { CodeExecutionToolCall } from '../component/parts/CodeExecutionToolCall';
import type {
  ToolCallCommon,
  ToolCallContext,
  ToolUsePart,
} from '../component/parts/shared';
import { useOptionalAgentSession } from '../context/AgentSessionContext';
import { useCodeExecutionRecord } from './code-execution-record';
import { DeclinedProgramLine } from './PermissionToolParts';

/** Production wiring; the result components receive only data and context. */
export function CodeExecutionPart(props: {
  part: ToolUsePart;
  common: ToolCallCommon;
  context: ToolCallContext;
}) {
  const {
    receipt,
    requestedExecutionId,
    executionId,
    query,
    source,
    program,
    permission,
    record,
    error,
  } = useCodeExecutionRecord(
    () => props.part,
    () => props.context.sessionId,
    () => props.context.inFlight
  );

  if (import.meta.env.DEV) {
    let loggedCall: string | undefined;
    // Log complete dispatched input, not the model's pending argument chunks.
    createEffect(
      on(
        [
          () => props.part.status,
          () => props.context.sessionId,
          () => props.common.id,
          requestedExecutionId,
          source,
        ],
        ([status, sessionId, toolCallId, executionId, source]) => {
          if (status === 'pending' || !executionId || source === undefined)
            return;
          const call = `${sessionId}:${toolCallId}`;
          if (loggedCall === call) return;
          loggedCall = call;
          const module = program()?.module;
          console.log(
            '[Code mode] ExecuteCode',
            { sessionId, executionId, toolCallId },
            module ? `\n${source}\n// module\n${module}` : `\n${source}`
          );
        }
      )
    );
  }

  const status = () => record()?.status ?? receipt()?.status;
  const common = (): ToolCallCommon => {
    const outcome = status();
    if (!outcome || outcome === 'succeeded' || outcome === 'running')
      return props.common;
    return {
      ...props.common,
      status: 'failed',
      unsuccessful: true,
      // Nothing says who cancelled a program, so no outcome is named.
      trailing: undefined,
    };
  };

  const session = useOptionalAgentSession();
  const agent = () =>
    session?.bot()?.name ?? t('agentPermissionsChat.theAgent');
  const blocked = () => {
    const current = permission();
    return current?.status === 'blocked' ? current : undefined;
  };
  const declined = () => {
    const current = permission();
    return current?.status === 'declined' ? current : undefined;
  };

  return (
    <Switch>
      <Match when={blocked()}>
        {(current) => (
          <BlockedPermissionsNotice
            agentId={session?.bot()?.id ?? session?.session()?.botId}
            agent={agent()}
            methods={current().methods}
          />
        )}
      </Match>
      <Match when={declined()}>
        {(current) => <DeclinedProgramLine permission={current()} />}
      </Match>
      <Match when={true}>
        <Suspense
          fallback={
            <Skeleton.Root
              label="Loading workspace activity"
              class="flex h-8 items-center gap-2"
            >
              <Skeleton.Box radius="sm" class="size-4" />
              <Skeleton.Line size="xs" width={160} />
            </Skeleton.Root>
          }
        >
          <CodeExecutionToolCall
            common={common()}
            context={props.context}
            record={record()}
            program={program()}
            error={error()}
            loading={Boolean(executionId()) && query.isPending}
            unavailable={
              query.isError || (query.isSuccess && record() === undefined)
            }
          />
        </Suspense>
      </Match>
    </Switch>
  );
}
