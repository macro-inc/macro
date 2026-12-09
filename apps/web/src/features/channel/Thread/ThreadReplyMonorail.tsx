import { RailLine } from '@ui';
import { Show } from 'solid-js';

type ThreadReplyMonorailProps = {
  /** Grouped replies have no avatar; the rail runs straight through them. */
  grouped?: boolean;
  /** The last reply with an avatar: the rail ends above that avatar. */
  terminal?: boolean;
};

/**
 * The rail for one reply row of an unindented thread. Replies sit in the
 * root's avatar column, so a single straight rail joins the avatars, broken
 * by the shared clearance around each one.
 */
export function ThreadReplyMonorail(props: ThreadReplyMonorailProps) {
  return (
    <Show
      when={!props.grouped}
      fallback={<RailLine class="inset-y-0 left-(--left-of-channel-rail)" />}
    >
      <RailLine
        class="top-0 left-(--left-of-channel-rail)"
        style={{
          height:
            'calc(var(--regular-message-padding-t) - var(--channel-rail-clearance))',
        }}
      />
      <Show when={!props.terminal}>
        <RailLine
          class="bottom-0 left-(--left-of-channel-rail)"
          style={{
            top: 'calc(var(--regular-message-padding-t) + var(--user-icon-width) + var(--channel-rail-clearance))',
          }}
        />
      </Show>
    </Show>
  );
}
