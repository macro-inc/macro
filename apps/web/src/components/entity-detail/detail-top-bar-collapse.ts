import type { PriorityCollapser } from '@app/components/priority-collapse/createPriorityCollapser';
import {
  type Accessor,
  createComputed,
  createSignal,
  onCleanup,
} from 'solid-js';

export type DetailTopBarCollapseOptions = {
  /** Whether the top bar renders section tabs that can collapse to icons. */
  hasNavigation?: Accessor<boolean>;
  /** Whether trailing actions include a secondary copy-link button to hide before compacting breadcrumbs. */
  hasCopyLink?: Accessor<boolean>;
  /** Caller-forced compact breadcrumbs (e.g. phone layout). */
  compactLocation?: Accessor<boolean>;
};

export type DetailTopBarCollapseState = {
  labelsHidden: Accessor<boolean>;
  compactTabs: Accessor<boolean>;
  copyLinkHidden: Accessor<boolean>;
  compactLocation: Accessor<boolean>;
};

function createConditionalCollapseItem(
  collapser: PriorityCollapser,
  id: string,
  priority: number,
  enabled: Accessor<boolean>
): Accessor<boolean> {
  const [collapsed, setCollapsed] = createSignal(false);

  createComputed(() => {
    if (!enabled()) {
      setCollapsed(false);
      return;
    }
    const unregister = collapser.register({
      id,
      priority,
      collapsed,
      setCollapsed: (value) => setCollapsed(value),
    });
    onCleanup(unregister);
  });

  return () => enabled() && collapsed();
}

/**
 * Registers detail top-bar chrome with a priority collapser so header action
 * labels (consistent with `@max-[600px]/split-header`), section tabs, copy
 * link, and the return breadcrumb give up space in order before the entity
 * title truncates.
 */
export function createDetailTopBarCollapse(
  collapser: PriorityCollapser,
  options: DetailTopBarCollapseOptions = {}
): DetailTopBarCollapseState {
  // Priority 1 matches `HeaderActionButton`'s `@max-[600px]/split-header`
  // rule so crossing 600px never inverts priorities or re-collapses tabs.
  const labelsHidden = createConditionalCollapseItem(
    collapser,
    'header-action-labels',
    1,
    () => true
  );

  const compactTabs = createConditionalCollapseItem(
    collapser,
    'detail-tabs',
    2,
    () => Boolean(options.hasNavigation?.())
  );

  const copyLinkHidden = createConditionalCollapseItem(
    collapser,
    'copy-link',
    3,
    () => Boolean(options.hasCopyLink?.())
  );

  const collapsedLocation = createConditionalCollapseItem(
    collapser,
    'compact-location',
    4,
    () => !options.compactLocation?.()
  );

  return {
    labelsHidden,
    compactTabs,
    copyLinkHidden,
    compactLocation: () =>
      Boolean(options.compactLocation?.()) || collapsedLocation(),
  };
}
