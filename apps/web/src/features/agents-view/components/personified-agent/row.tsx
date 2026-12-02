import { ViewSidebar } from '@app/components/view-shell';
import { cn, pressHandlers, Tooltip } from '@ui';
import { Show } from 'solid-js';
import type { AgentPortrait } from '../../core/agent-portrait';
import type { AgentPresence } from '../../core/personified-agents';
import { SessionStatusGlyph } from '../session-status-glyph/session-status-glyph';
import { GeneratedPortrait } from './generated-portrait';

/** A row's fixed height, for a list that caps itself at a whole number of rows. */
export const PERSONIFIED_AGENT_ROW_HEIGHT = 58;

/**
 * One agent as a person in the sidebar: its picture with a status badge, its
 * name, and one line about what it last did or is doing.
 */
export function PersonifiedAgentRow(props: {
  agentId: string;
  name: string;
  avatarUrl?: string;
  /** Drawn when the agent has no picture of its own. */
  portrait: AgentPortrait;
  presence: AgentPresence;
  /** Read out with the name; the badge itself is decorative. */
  presenceLabel: string;
  line: string;
  /** The agent cannot run right now; `line` says why. */
  unavailable?: boolean;
  active?: boolean;
  onOpen: () => void;
}) {
  let nameElement: HTMLSpanElement | undefined;
  let lineElement: HTMLSpanElement | undefined;
  const truncated = (element: HTMLElement | undefined) =>
    !!element && element.scrollWidth > element.clientWidth;
  // One hint for the row: it opens when either the name or the line is cut,
  // and then gives both in full.
  const cutText = () => (truncated(nameElement) ? nameElement : lineElement);

  return (
    <ViewSidebar.Item
      as="div"
      active={props.active}
      // The badge's ring is cut in the row's own fill, which the item paints
      // as a translucent overlay on the panel.
      class={cn(
        'group/agent relative h-[58px] items-center gap-3 py-2 text-ink [--agent-row-surface:var(--color-panel)]',
        props.active
          ? '[--agent-row-surface:color-mix(in_srgb,var(--color-panel),var(--color-content-0)_6%)]'
          : 'hover:[--agent-row-surface:color-mix(in_srgb,var(--color-panel),var(--color-content-0)_3%)]'
      )}
      data-personified-agent={props.agentId}
      data-presence={props.presence}
      data-unavailable={props.unavailable ? '' : undefined}
    >
      <Tooltip.Root placement="right" measureTarget={cutText}>
        <Tooltip.Trigger
          as="button"
          type="button"
          class="absolute inset-0 rounded-lg outline-none focus-visible:outline-2 focus-visible:outline-accent"
          aria-label={props.name}
          aria-description={`${props.presenceLabel}, ${props.line}`}
          aria-current={props.active ? 'page' : undefined}
          {...pressHandlers(() => props.onOpen())}
        />
        <Tooltip.Portal>
          <Tooltip.Content>
            {/* The tooltip surface lays its children in a row; name above line. */}
            <span class="flex max-w-72 flex-col items-start gap-0.5 text-left">
              <span class="font-medium text-ink">{props.name}</span>
              <span>{props.line}</span>
            </span>
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
      <span class="pointer-events-none relative block size-[42px] shrink-0">
        <span
          class={cn(
            'block size-full overflow-hidden rounded-full bg-surface-2',
            props.unavailable && 'opacity-40 grayscale'
          )}
        >
          <Show
            when={props.avatarUrl}
            fallback={
              <GeneratedPortrait portrait={props.portrait} class="size-full" />
            }
          >
            {(url) => <img src={url()} alt="" class="size-full object-cover" />}
          </Show>
        </span>
        <span
          data-agent-presence-badge={props.presence}
          class="absolute -right-0.5 -bottom-0.5 flex size-[18px] items-center justify-center rounded-full bg-control-raised ring-2 ring-(--agent-row-surface)"
        >
          <SessionStatusGlyph state={props.presence} />
        </span>
      </span>
      <span class="pointer-events-none relative flex min-w-0 flex-1 flex-col gap-1">
        <span
          ref={nameElement}
          class="min-w-0 truncate text-[15px] leading-5 font-medium text-ink"
        >
          {props.name}
        </span>
        <span
          ref={lineElement}
          class="min-w-0 truncate text-[13.5px] leading-[18px] text-ink-muted"
        >
          {props.line}
        </span>
      </span>
    </ViewSidebar.Item>
  );
}
