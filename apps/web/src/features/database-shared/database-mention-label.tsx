import type { JSX } from 'solid-js';
import { match } from 'ts-pattern';
import type { DatabaseEntityType } from '../database/core/column-inference';

function mentionTypeLabel(type: DatabaseEntityType): string {
  return match(type)
    .with('USER', () => 'Person')
    .with('DOCUMENT', () => 'Document')
    .with('TASK', () => 'Task')
    .with('CHANNEL', () => 'Channel')
    .with('PROJECT', () => 'Project')
    .with('INITIATIVE', () => 'Project')
    .with('CHAT', () => 'Chat')
    .with('THREAD', () => 'Email')
    .with('COMPANY', () => 'Company')
    .with('CONTACT', () => 'Contact')
    .with('CALL_RECORD', () => 'Call')
    .with('CALENDAR_EVENT', () => 'Event')
    .with('DATABASE_ROW', () => 'Row')
    .exhaustive(() => 'Item');
}

export function DatabaseMentionLabel(props: {
  name: string;
  icon: JSX.Element;
  entityType: DatabaseEntityType;
}) {
  // A native title, set only while the name is cut off, shows the whole of
  // it; a styled tooltip in every cell of a column costs a Kobalte root each.
  let text!: HTMLSpanElement;
  const titleWhenCutOff = (event: PointerEvent) => {
    const root = event.currentTarget as HTMLElement;
    if (text.scrollWidth > text.clientWidth)
      root.title = text.textContent ?? '';
    else root.removeAttribute('title');
  };
  return (
    <span
      class="inline-flex min-w-0 max-w-full items-center"
      onPointerEnter={titleWhenCutOff}
    >
      <span class="flex min-w-0 items-center gap-1.5">
        <span
          class="pointer-events-none flex size-4 shrink-0 items-center"
          aria-hidden="true"
        >
          {props.icon}
        </span>
        <span ref={text} class="truncate" data-database-mention-label>
          {props.name || mentionTypeLabel(props.entityType)}
        </span>
      </span>
    </span>
  );
}

export function DatabaseMentionPlaceholder(props: {
  entityType: DatabaseEntityType;
}) {
  return (
    <span class="truncate text-ink-muted">
      {mentionTypeLabel(props.entityType)}
    </span>
  );
}
