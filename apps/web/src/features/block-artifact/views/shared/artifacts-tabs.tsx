/**
 * The Artifacts page's tabs: All, Yours, Shared with you and, for someone on
 * a team, Team gallery, each with its count.
 */

import { t } from '@app/lib/i18n';
import { Tabs, type TabsSize } from '@ui';
import { match } from 'ts-pattern';
import type { ArtifactsPageModel, ArtifactsTab } from '../../core/gallery';

/** A tab's name, for its pill and its hotkey's description. */
export function artifactsTabLabel(tab: ArtifactsTab): string {
  return match(tab)
    .with('all', () => t('artifacts.tabAll'))
    .with('yours', () => t('artifacts.tabYours'))
    .with('shared', () => t('artifacts.tabShared'))
    .with('team', () => t('artifacts.tabTeam'))
    .exhaustive();
}

export function ArtifactsTabs(props: {
  model: ArtifactsPageModel;
  size?: TabsSize;
  /** Let the pills flow onto a second line where four don't fit. */
  wrap?: boolean;
  ref?: (element: HTMLElement) => void;
}) {
  return (
    <Tabs
      aria-label={t('artifacts.tabsLabel')}
      ref={props.ref}
      size={props.size}
      wrap={props.wrap}
      touch="pills"
      options={props.model.tabs().map((tab) => ({
        value: tab.id,
        label: artifactsTabLabel(tab.id),
        // Counts wait for the list; a 0 while loading would mislead.
        count: props.model.status() === 'loading' ? undefined : tab.count,
      }))}
      value={props.model.tab()}
      onChange={props.model.setTab}
    />
  );
}
