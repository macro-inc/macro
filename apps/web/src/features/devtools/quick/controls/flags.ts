import { flagsSnapshotSchema } from '../../core/flags';
import type { QuickControl, QuickSource } from '../registry';

/**
 * One toggle for each flag flagPig can override (a local stack only), which
 * flips it in flagPig at once, and the save that keeps the overrides. None
 * shows until the user chooses it in Customize.
 */
export default {
  source: 'flags',
  order: 30,
  controls(snapshot) {
    const parsed = flagsSnapshotSchema.safeParse(snapshot);
    if (!parsed.success || !parsed.data.writable) return [];
    const { flags, unsaved } = parsed.data;

    const toggles = flags
      .filter((flag) => flag.overridable)
      .map(
        (flag): QuickControl => ({
          id: flag.id,
          label: flag.id,
          on: flag.value,
          action: 'setOverride',
          args: { id: flag.id, value: !flag.value },
        })
      );

    return [
      ...toggles,
      {
        id: 'save',
        label: 'Save overrides',
        action: 'save',
        // Shows on its own while flagPig holds unsaved overrides.
        always: unsaved,
      },
    ];
  },
} satisfies QuickSource;
