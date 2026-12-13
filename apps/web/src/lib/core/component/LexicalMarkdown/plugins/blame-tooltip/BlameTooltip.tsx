import {
  authorPrincipalId,
  peerAuthorId,
  useAuthorName,
} from '@block-md/history/author';
import { UserIcon } from '@core/component/UserIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  getDisplayName,
  getDisplayNameParts,
  getShownEmail,
  tryMacroId,
} from '@core/user';
import { formatRelativeTimestamp } from '@entity';
import { useLatestNodeBlame } from '@queries/blame';
import { createScheduled, debounce } from '@solid-primitives/scheduled';
import { Surface, tooltipClasses } from '@ui';
import { tooltipsEnabled } from '@ui/signals/signals';
import {
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  Show,
} from 'solid-js';
import type { Store } from 'solid-js/store';
import type { BlameTooltipState } from './blameTooltipState';

const FETCH_DELAY_MS = 400;
const SHOW_DELAY_MS = 500;
/** Space between the label and the drag handle it belongs to. */
const HANDLE_GAP_PX = 4;
/** The least space kept between the label and the viewport's left edge. */
const VIEWPORT_GAP_PX = 8;
/**
 * Less room than this left of the handle hides the label: the avatar, the
 * longest time ('12:59PM yesterday') and a few letters of the name.
 */
const MIN_LABEL_WIDTH_PX = 184;

function UserLine(props: { authorId: string; editedAt: Date }) {
  const name = useAuthorName(
    () => props.authorId,
    (userId) => {
      const macroId = tryMacroId(userId);
      return (
        getDisplayNameParts(macroId).firstName ||
        (macroId ? (getShownEmail(macroId) ?? getDisplayName(macroId)) : userId)
      );
    }
  );

  return (
    <span class="flex min-w-0 items-center gap-1">
      <UserIcon
        id={authorPrincipalId(props.authorId)}
        size="sm"
        suppressClick
        showTooltip={false}
      />
      {/* Only the name gives way when room is short; the time stays whole. */}
      <span class="min-w-0 truncate">{name()},</span>
      <span class="shrink-0">{formatRelativeTimestamp(props.editedAt)}</span>
    </span>
  );
}

/**
 * Who last edited a block, shown as the tooltip of its drag handle. It sits to
 * the left of the handle, past the start of the text, so it never covers
 * document text; it may lie over the gutter and the app chrome beside it, as
 * other tooltips do. Too little room before the viewport's edge hides it.
 */
export function BlameTooltip(props: {
  state: Store<BlameTooltipState>;
  documentId: string;
}) {
  const [visible, setVisible] = createSignal(false);
  const right = () => props.state.handleLeft - HANDLE_GAP_PX;
  const room = () => right() - VIEWPORT_GAP_PX;
  // Like every tooltip: off on touch screens and when turned off in settings.
  const fits = () =>
    room() >= MIN_LABEL_WIDTH_PX && !isTouchDevice() && tooltipsEnabled();
  let showTimer: ReturnType<typeof setTimeout> | null = null;

  // Only commits to a new block after FETCH_DELAY_MS on the same handle.
  const scheduled = createScheduled((fn) => debounce(fn, FETCH_DELAY_MS));
  const queriedNodeIds = createMemo<string>((prev) => {
    // No room for the label: don't ask who edited the block.
    const active = props.state.hovering && fits() ? props.state.nodeIds : '';
    return scheduled() ? active : prev;
  }, '');

  const hide = () => {
    if (showTimer) clearTimeout(showTimer);
    showTimer = null;
    setVisible(false);
  };

  const latest = useLatestNodeBlame(props.documentId, () =>
    queriedNodeIds() ? queriedNodeIds().split(' ') : []
  );

  // Show after the pointer rests on a handle; a new handle starts over.
  createEffect(() => {
    const { hovering, nodeIds } = props.state;
    hide();
    if (!hovering || !nodeIds) return;
    showTimer = setTimeout(() => setVisible(true), SHOW_DELAY_MS);
  });

  onCleanup(hide);

  const blame = () => {
    if (!visible() || !fits() || queriedNodeIds() !== props.state.nodeIds)
      return undefined;
    const data = latest();
    if (!data?.userId) return undefined;
    return {
      authorId: peerAuthorId(data.peerId, {
        userId: data.userId,
        actor: data.actor,
      }),
      editedAt: data.editedAt,
    };
  };

  return (
    <Show when={blame()}>
      {(b) => (
        <div
          class="pointer-events-none fixed z-tool-tip w-max -translate-x-full -translate-y-1/2 select-none"
          style={{
            left: `${right()}px`,
            top: `${(props.state.handleTop + props.state.handleBottom) / 2}px`,
            // A long name truncates instead of leaving the viewport.
            'max-width': `${room()}px`,
          }}
        >
          <Surface
            class={tooltipClasses({
              class: 'h-auto w-fit max-w-full px-2 py-1',
            })}
            depth={3}
          >
            <UserLine authorId={b().authorId} editedAt={b().editedAt} />
          </Surface>
        </div>
      )}
    </Show>
  );
}
