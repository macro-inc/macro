/**
 * Work the agent delegated to another agent: the brief, whatever of the
 * subagent's own activity the harness attributed to it (nested through the
 * same part components), and what it reported back.
 */

import { modelLabel } from '@core/component/AI/constant/model-label';
import type {
  MessagePart,
  SubagentResult,
  ToolDetail,
} from '@service-agent-fold/generated/types';
import { Index, type JSX, Match, Show, Switch } from 'solid-js';
import { thoughtIsStreaming } from '../../state/thought-streaming';
import { FoldedOutput, Thought, ToolCard } from '../../ui';
import {
  type ToolCallCommon,
  type ToolCallContext,
  toolUsedAfter,
} from './shared';
import { TextPart } from './TextPart';
import { ToolCallPart } from './ToolCallPart';

type SubagentDetail = Extract<ToolDetail, { kind: 'subagent' }>;

/** `1 tool · 3.5s`, from whatever the harness reported. */
function resultSummary(result: SubagentResult): string | undefined {
  const facts: string[] = [];
  if (result.toolUses != null) {
    facts.push(result.toolUses === 1 ? '1 tool' : `${result.toolUses} tools`);
  }
  if (result.durationMs != null) {
    facts.push(
      result.durationMs >= 1000
        ? `${(result.durationMs / 1000).toFixed(1)}s`
        : `${result.durationMs}ms`
    );
  }
  return facts.length > 0 ? facts.join(' · ') : undefined;
}

/** A subagent's nested part: prose, reasoning, or one of its tool calls. */
function ChildPart(props: {
  part: MessagePart;
  index: number;
  /** The subagent's parts this one sits among. */
  siblings: readonly MessagePart[];
  context: ToolCallContext;
}) {
  const inFlight = () => props.context.inFlight;
  return (
    <Switch>
      <Match when={props.part.kind === 'text' && props.part}>
        {(part) => <TextPart text={part().text} />}
      </Match>
      <Match when={props.part.kind === 'thought' && props.part}>
        {(part) => (
          <Thought
            text={part().text}
            active={thoughtIsStreaming(
              inFlight(),
              props.index,
              props.siblings.length
            )}
          />
        )}
      </Match>
      <Match when={props.part.kind === 'tool_use' && props.part}>
        {(part) => (
          <ToolCallPart
            part={part()}
            context={{
              ...props.context,
              // A child's slot is its own; the parent's index is not it.
              partIndex: props.index,
              followedBy: toolUsedAfter(props.siblings, props.index),
            }}
          />
        )}
      </Match>
    </Switch>
  );
}

export function SubagentToolCall(props: {
  detail: SubagentDetail;
  common: ToolCallCommon;
  context: ToolCallContext;
}): JSX.Element {
  const working = () =>
    props.common.status === 'pending' || props.common.status === 'running';
  // Children only shimmer while both the subagent and the turn are live.
  const childContext = () => ({
    ...props.context,
    inFlight: working() && props.context.inFlight,
  });
  const subtitle = () =>
    [props.detail.agentType, props.detail.background ? 'background' : undefined]
      .filter(Boolean)
      .join(' · ') || undefined;
  // Delegated work can run for minutes, so the row always says where it is.
  // A background subagent's call completes at once; with no report back yet
  // it is not done, only started.
  const settledTrailing = () => {
    const result = props.detail.result;
    if (result) return resultSummary(result) || 'Done';
    return props.detail.background ? 'In background' : 'Done';
  };
  const trailing = () =>
    props.common.trailing ??
    (props.detail.result?.error != null
      ? undefined
      : working()
        ? 'Running'
        : settledTrailing());
  const hasBody = () =>
    props.detail.prompt != null ||
    props.detail.children.length > 0 ||
    props.detail.result != null;

  return (
    <ToolCard
      title={props.detail.title}
      subtitle={subtitle()}
      status={props.common.status}
      trailing={trailing()}
      hasContent={hasBody()}
    >
      <Show when={hasBody()}>
        <div class="flex flex-col gap-2">
          <Show when={props.detail.prompt}>
            {(prompt) => (
              <section class="flex flex-col gap-1">
                <h4 class="text-xs text-ink-disabled">Instructions</h4>
                <blockquote class="max-h-40 overflow-y-auto overscroll-contain border-l-2 border-edge-muted pl-2 text-xs text-ink-muted whitespace-pre-wrap wrap-break-word">
                  {prompt()}
                </blockquote>
              </section>
            )}
          </Show>
          <Show when={props.detail.children.length > 0}>
            <div
              role="region"
              aria-label="Agent activity"
              tabIndex={0}
              class="flex max-h-40 flex-col overflow-y-auto overscroll-contain border-l-2 border-edge-muted pl-2"
            >
              <Index each={props.detail.children}>
                {(child, index) => (
                  <div class="min-h-8 shrink-0">
                    <ChildPart
                      part={child()}
                      index={index}
                      siblings={props.detail.children}
                      context={childContext()}
                    />
                  </div>
                )}
              </Index>
            </div>
          </Show>
          <Show when={props.detail.result}>
            {(result) => (
              <section class="flex flex-col gap-1">
                <h4 class="text-xs text-ink-disabled">Result</h4>
                <Show when={result().error}>
                  {(error) => <FoldedOutput text={error()} />}
                </Show>
                <Show when={result().text}>
                  {(text) => <TextPart text={text()} />}
                </Show>
                <Show when={result().model}>
                  {(model) => (
                    <span class="text-xs text-ink-extra-muted">
                      {modelLabel(model())}
                    </span>
                  )}
                </Show>
                <Show when={result().tokens != null}>
                  <span class="text-xs text-ink-extra-muted">
                    {result().tokens?.toLocaleString()} tokens
                  </span>
                </Show>
              </section>
            )}
          </Show>
        </div>
      </Show>
    </ToolCard>
  );
}
