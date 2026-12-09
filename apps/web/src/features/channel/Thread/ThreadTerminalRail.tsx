import { RailElbow } from '@ui';

/** Curves the parent spine toward the reply action without touching it. */
export function ThreadTerminalRail() {
  return (
    <RailElbow
      class="left-(--left-of-channel-rail) h-8"
      style={{
        bottom: 'calc(var(--thread-padding-y) + 1.5rem)',
        width:
          'calc(var(--thread-shift) - var(--user-icon-width) / 2 - var(--channel-rail-clearance))',
      }}
    />
  );
}
