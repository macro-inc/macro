import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery, useIsTeamAdmin } from '@queries/team/teams';
import { EmptyStatePanel } from '@ui';
import { For, type JSX, Match, type ParentProps, Show, Switch } from 'solid-js';

/** Rows of placeholder at the height a pane's rows load at. */
export function PaneLoading(props: { rows?: number }) {
  return (
    <ListSkeleton.Root label={t('teammateSidebar.loading')} class="px-2 py-3">
      <For each={Array.from({ length: props.rows ?? 4 })}>
        {(_, index) => (
          <ListSkeleton.Row>
            <ListSkeleton.Bar class="size-4 rounded-md" />
            <ListSkeleton.Bar class={index() % 2 ? 'w-2/3' : 'w-1/2'} />
          </ListSkeleton.Row>
        )}
      </For>
    </ListSkeleton.Root>
  );
}

/**
 * The panes' empty and error states fill the pane and sit a fixed distance
 * below its top, the same in every pane, never centered in the height left.
 */
function PaneState(props: {
  title: string;
  description?: string;
  onRetry?: () => void;
}) {
  return (
    <EmptyStatePanel
      centered
      title={props.title}
      description={props.description}
      primaryAction={
        props.onRetry
          ? { label: t('teammateSidebar.retry'), onClick: props.onRetry }
          : undefined
      }
      topSpacerClass="basis-6 mobile:basis-6"
      class="w-full min-h-0 flex-1 px-6 pb-6 touch:pt-0"
    />
  );
}

/** A pane with nothing to show: what would be here, and why it isn't. */
export function PaneMessage(props: { title: string; description?: string }) {
  return <PaneState title={props.title} description={props.description} />;
}

/**
 * A pane only the agent's team owners and admins may read: anyone else sees
 * admins only, and its reads never start for them. Until the viewer's role
 * loads it loads; if the role can't be read, the pane's own read decides.
 */
export function AdminsOnly(props: ParentProps<{ teamId: string }>) {
  const team = useCurrentTeamQuery();
  const isTeamAdmin = useIsTeamAdmin();
  return (
    <Switch fallback={<PaneMessage title={t('teammateSidebar.adminsOnly')} />}>
      <Match when={team.isPending}>
        <PaneLoading />
      </Match>
      <Match when={!queryReadyGate(team) || isTeamAdmin(props.teamId)}>
        {props.children}
      </Match>
    </Switch>
  );
}

/** A read that failed, with a way to try again. */
export function PaneError(props: { title: string; onRetry: () => void }) {
  return <PaneState title={props.title} onRetry={() => props.onRetry()} />;
}

/** A pane's heading row: what it is, and a short fact on the right. */
export function PaneHeading(props: { title: string; detail?: JSX.Element }) {
  return (
    <div class="flex items-baseline justify-between gap-3 px-4 pt-4 pb-2">
      <h3 class="text-base font-semibold text-ink">{props.title}</h3>
      <Show when={props.detail}>
        <span class="min-w-0 truncate text-xs text-ink-muted">
          {props.detail}
        </span>
      </Show>
    </div>
  );
}
