import { t } from '@app/lib/i18n';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import { cn } from '@ui';
import { createSignal, type JSX, Match, Show, Switch } from 'solid-js';

/** How the teammate is doing, as one dot colour. */
export type TeammateTone = 'live' | 'busy' | 'idle' | 'attention';

/** Longest role, in characters; matches the server's limit. */
const MAX_ROLE_CHARS = 4000;

/** What an owner or admin can change from the head. */
export type TeammateIdentityEdits = {
  /** Opens the portrait editor. */
  onEditFace: () => void;
  onRename: (name: string) => void;
  onRoleChange: (role: string) => void;
};

/**
 * The sidebar's head: the teammate's face large, its name, what it does and
 * how it is doing. The face is whatever avatar the caller renders. With
 * `edits`, the face opens the portrait editor and the name and role edit in
 * place; without, all of it is read only. `menu` is the teammate's ⋯, in
 * the head's top corner.
 */
export function TeammateIdentity(props: {
  face: JSX.Element;
  name: string;
  role: string;
  status: string;
  tone: TeammateTone;
  /** Smaller on phones, where the sheet is short. */
  compact?: boolean;
  edits?: TeammateIdentityEdits;
  menu?: JSX.Element;
}) {
  return (
    <header class="relative flex flex-col items-center gap-1 px-4 pt-6 pb-4 text-center">
      <Show when={props.menu}>
        <div class="absolute top-2 right-2">{props.menu}</div>
      </Show>
      <div
        class={cn(
          'relative mb-2 shrink-0',
          props.compact ? 'size-20' : 'size-24'
        )}
      >
        <Show when={props.edits} fallback={props.face}>
          {(edits) => (
            <button
              type="button"
              data-teammate-edit-face
              aria-label={t('teammateSidebar.changePicture', {
                name: props.name,
              })}
              class="block size-full rounded-full outline-none focus-visible:outline-2 focus-visible:outline-accent not-touch:hover:opacity-90"
              onClick={() => edits().onEditFace()}
            >
              {props.face}
            </button>
          )}
        </Show>
        <span
          aria-hidden="true"
          data-teammate-tone={props.tone}
          class={cn(
            'pointer-events-none absolute right-1 bottom-1 size-3.5 rounded-full ring-2 ring-surface',
            props.tone === 'live' && 'bg-success',
            props.tone === 'busy' && 'bg-accent',
            props.tone === 'idle' && 'bg-ink-extra-muted',
            props.tone === 'attention' && 'bg-failure'
          )}
        />
      </div>
      <Show
        when={props.edits}
        fallback={
          <h2 class="max-w-full truncate text-lg font-semibold text-ink">
            {props.name}
          </h2>
        }
      >
        {(edits) => (
          <h2 class="flex max-w-full justify-center text-lg font-semibold text-ink">
            <InlineTitleEditor
              value={props.name}
              placeholder={t('teammateSidebar.namePlaceholder')}
              ariaLabel={t('teammateSidebar.rename')}
              class="text-center text-lg"
              onRename={(name) => edits().onRename(name)}
            />
          </h2>
        )}
      </Show>
      <Show
        when={props.edits}
        fallback={
          <Show when={props.role}>
            <p class="line-clamp-2 max-w-full text-sm text-ink-muted">
              {props.role}
            </p>
          </Show>
        }
      >
        {(edits) => (
          <RoleEditor
            role={props.role}
            onChange={(role) => edits().onRoleChange(role)}
          />
        )}
      </Show>
      <p
        role="status"
        class={cn(
          'text-sm',
          props.tone === 'live' && 'text-success',
          props.tone === 'attention' && 'text-failure',
          (props.tone === 'idle' || props.tone === 'busy') && 'text-ink-muted'
        )}
      >
        {props.status}
      </p>
    </header>
  );
}

/** Grow a one-line field to the lines its text wraps to, and no further. */
function fitToContent(element: HTMLTextAreaElement) {
  element.style.height = 'auto';
  element.style.height = `${element.scrollHeight}px`;
}

/**
 * The role line, which a click turns into a field: Enter or leaving it
 * saves, Shift+Enter adds a line, Escape puts it back.
 */
function RoleEditor(props: { role: string; onChange: (role: string) => void }) {
  const [draft, setDraft] = createSignal<string>();
  let cancelled = false;

  const start = () => {
    cancelled = false;
    setDraft(props.role);
  };
  const finish = () => {
    const next = draft()?.trim();
    setDraft(undefined);
    if (cancelled || next === undefined || next === props.role.trim()) return;
    props.onChange(next);
  };

  return (
    <Switch>
      <Match when={draft() !== undefined}>
        {/* Set like the line it replaces (size, line height, padding,
            centring), so opening it moves no text; it grows a line only
            when the role wraps. */}
        <textarea
          ref={(element) =>
            // Measured once it is in the page, where it has a width.
            queueMicrotask(() => {
              fitToContent(element);
              element.focus();
            })
          }
          data-teammate-role-input
          aria-label={t('teammateSidebar.role')}
          placeholder={t('teammateSidebar.rolePlaceholder')}
          maxLength={MAX_ROLE_CHARS}
          rows={1}
          value={draft() ?? ''}
          class="block w-full resize-none overflow-hidden rounded-md bg-hover px-1 text-center text-sm text-ink-muted outline-none placeholder:text-ink-extra-muted focus-visible:outline-2 focus-visible:outline-accent"
          onInput={(event) => {
            setDraft(event.currentTarget.value);
            fitToContent(event.currentTarget);
          }}
          onBlur={finish}
          onKeyDown={(event) => {
            if (event.isComposing) return;
            if (event.key === 'Enter' && !event.shiftKey) {
              event.preventDefault();
              finish();
            } else if (event.key === 'Escape') {
              event.preventDefault();
              event.stopPropagation();
              cancelled = true;
              finish();
            }
          }}
        />
      </Match>
      <Match when={true}>
        <button
          type="button"
          data-teammate-edit-role
          aria-label={t('teammateSidebar.editRole')}
          class={cn(
            'line-clamp-2 max-w-full rounded-md px-1 text-sm outline-none focus-visible:outline-2 focus-visible:outline-accent not-touch:hover:bg-hover',
            props.role ? 'text-ink-muted' : 'text-ink-extra-muted'
          )}
          onClick={start}
        >
          {props.role || t('teammateSidebar.rolePlaceholder')}
        </button>
      </Match>
    </Switch>
  );
}
