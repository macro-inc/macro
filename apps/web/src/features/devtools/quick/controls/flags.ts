import { flagsSnapshotSchema } from '../../core/flags';
import type { QuickControl, QuickSource } from '../registry';

/**
 * One toggle for each flag that takes a local override, and the reload that
 * applies them. None shows until the user chooses it in Customize.
 */
export default {
  source: 'flags',
  order: 30,
  controls(snapshot) {
    const parsed = flagsSnapshotSchema.safeParse(snapshot);
    if (!parsed.success) return [];
    const { flags } = parsed.data;

    const toggles = flags
      .filter((flag) => flag.overridable)
      .map((flag): QuickControl => {
        // The value after a reload: a click stores an override, which the
        // page reads at its next load. A removed override (`null`) shows
        // the page's value until then.
        const on = flag.stored ?? flag.value;
        return {
          id: flag.id,
          label: flag.id,
          on,
          action: 'setOverride',
          args: { id: flag.id, value: !on },
        };
      });

    return [
      ...toggles,
      {
        id: 'reload',
        label: 'Reload to apply',
        action: 'reload',
        // Shows on its own while a stored override waits for a reload.
        always: flags.some((flag) => flag.stored !== undefined),
      },
    ];
  },
} satisfies QuickSource;
