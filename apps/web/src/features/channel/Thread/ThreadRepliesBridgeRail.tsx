import { RailLine } from '@ui';

/** Connects the root-message rail to the first reply across the reply padding. */
export function ThreadRepliesBridgeRail() {
  return (
    <RailLine class="top-0 left-(--left-of-channel-rail) h-(--thread-padding-y)" />
  );
}
