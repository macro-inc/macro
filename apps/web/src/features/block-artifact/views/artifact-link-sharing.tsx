/**
 * The share dialog's public link for an artifact. "Anyone with the link"
 * waits for the owner's team to allow public links, and choosing it asks
 * first: the confirmation says what a visitor gets and offers View as
 * visitor. Once public, the copied link is the public page's.
 */

import { toast } from '@core/component/Toast/Toast';
import type { LinkShareScope } from '@core/component/TopBar/linkShare';
import { fireAndForget } from '@core/util/fireAndForget';
import { openExternalUrl } from '@core/util/url';
import { useCopyLink } from '@core/util/useCopyLink';
import { getWebOrigin } from '@core/util/webOrigin';
import Eye from '@icon/system/regular/eye.svg';
import { queryClient } from '@queries/client';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { SharedReadResponse } from '@service-storage/generated/schemas/sharedReadResponse';
import { Button, confirmDialog } from '@ui';
import { type Accessor, createSignal, For, getOwner, Show } from 'solid-js';
import { publicPageLink, visitorPreviewLink } from '../core/public-link';
import { useArtifactTeamSettings } from '../queries/public';
import {
  keepSharedReadsCurrent,
  readsHeldOnPublicLink,
  sharedReadsQueryOptions,
} from '../queries/shared-reads';

/** Shared links open on the web, even from the desktop app. */
const webBase = () => `${getWebOrigin()}/app/`;

/** One read a visitor will see, in plain words. */
function sharedReadLine(read: SharedReadResponse): string {
  const rows =
    read.rowCount == null
      ? ''
      : `, ${read.rowCount} ${read.rowCount === 1 ? 'row' : 'rows'}`;
  const freshness = read.frozen
    ? 'frozen'
    : read.currentOnPublicLink
      ? 'kept up to date'
      : 'held at its current rows';
  return `${read.name}${read.databaseName ? ` (${read.databaseName}${rows})` : rows}, ${freshness}`;
}

/** What a visitor gets, said before the link turns public. */
function PublicLinkConfirmation(props: {
  reads: SharedReadResponse[];
  /** How many approved reads kept up to date a public link holds at their rows. */
  held: number;
  keepCurrent: Accessor<boolean>;
  setKeepCurrent: (keepCurrent: boolean) => void;
  onViewAsVisitor: () => void;
}) {
  return (
    <div class="flex flex-col gap-3">
      <p>
        Anyone with the link can open this page and always gets its current
        version.
      </p>
      <p>
        People in your organization see what they could already open, read-only.
      </p>
      <p>
        Everyone else, signed in or not, sees only what is written into the page
        itself and the reads you share through it. Nothing on the page reads or
        acts as them.
      </p>
      <Show
        when={props.reads.length > 0}
        fallback={<p>This artifact doesn’t share any reads.</p>}
      >
        <div class="flex flex-col gap-1">
          <p>They will see:</p>
          <ul class="list-disc pl-5">
            <For each={props.reads}>
              {(read) => <li>{sharedReadLine(read)}</li>}
            </For>
          </ul>
        </div>
      </Show>
      <Show when={props.held > 0}>
        <p>
          While the link is public, reads kept up to date stop refreshing, so
          visitors see the rows they have now and not rows that match later.
        </p>
        <label class="flex items-start gap-2">
          <input
            type="checkbox"
            checked={props.keepCurrent()}
            onChange={(event) =>
              props.setKeepCurrent(event.currentTarget.checked)
            }
          />
          <span>
            Keep {props.held === 1 ? 'that read' : `those ${props.held} reads`}{' '}
            up to date for visitors instead.
          </span>
        </label>
      </Show>
      <div>
        <Button variant="secondary" size="sm" onClick={props.onViewAsVisitor}>
          <Eye class="size-4" />
          View as visitor
        </Button>
      </div>
    </div>
  );
}

/**
 * The link-sharing controls' artifact rules, wrapped around the dialog's own
 * setters. While `active` is false (another item, or the dialog is closed)
 * everything passes through unchanged.
 */
export function useArtifactLinkSharing(options: {
  /** The dialog is open on an artifact the viewer owns. */
  active: Accessor<boolean>;
  documentId: Accessor<string>;
  scope: Accessor<LinkShareScope>;
  setLinkShareScope: (scope: LinkShareScope) => void;
  copyLink: () => void;
}) {
  const owner = getOwner();
  const copyEntityLink = useCopyLink();
  const team = useCurrentTeamQuery(options.active);
  const settings = useArtifactTeamSettings(
    () => options.active() && team.isSuccess && team.data !== null
  );

  /** The team's answer; `undefined` while it loads. No team allows nothing. */
  const allowed = (): boolean | undefined => {
    if (team.isSuccess && team.data === null) return false;
    if (settings.isError) return false;
    return settings.data?.publicLinksEnabled;
  };

  const confirmPublic = async () => {
    // The reads a visitor would see are the approved ones; a read that waits
    // shows nothing.
    const overview = await queryClient
      .fetchQuery(sharedReadsQueryOptions(options.documentId()))
      .catch(() => undefined);
    const reads = (overview?.reads ?? []).filter(
      (read) => read.grantedQueryId != null
    );
    // A public link holds shared rows unless the owner chooses otherwise;
    // the server holds them, and choosing otherwise approves them again.
    const held = readsHeldOnPublicLink(reads);
    const [keepCurrent, setKeepCurrent] = createSignal(false);
    const confirmed = await confirmDialog(
      {
        title: 'Make this artifact public?',
        body: (
          <PublicLinkConfirmation
            reads={reads}
            held={held.length}
            keepCurrent={keepCurrent}
            setKeepCurrent={setKeepCurrent}
            onViewAsVisitor={() =>
              openExternalUrl(
                visitorPreviewLink(webBase(), options.documentId())
              )
            }
          />
        ),
        confirmLabel: 'Make public',
      },
      { owner }
    );
    if (!confirmed) return;
    if (keepCurrent() && held.length > 0) {
      const failed = await keepSharedReadsCurrent(options.documentId(), held);
      if (failed > 0) {
        toast.failure('Some shared reads weren’t kept up to date', {
          subtext: 'The link stays as it was. Try again from the Access tab.',
        });
        return;
      }
    }
    options.setLinkShareScope('PUBLIC');
  };

  return {
    /** "Anyone with the link" shows but can't be chosen. */
    publicLinkDisabled: () => options.active() && allowed() !== true,
    /** Why it can't be chosen, once the team has answered. */
    publicLinkNote: () =>
      options.active() && allowed() === false
        ? 'A team admin can allow public links in team settings.'
        : undefined,
    setLinkShareScope: (scope: LinkShareScope) => {
      if (!options.active() || scope !== 'PUBLIC') {
        options.setLinkShareScope(scope);
        return;
      }
      fireAndForget(confirmPublic(), 'artifact-share');
    },
    copyLink: () => {
      if (!options.active() || options.scope() !== 'PUBLIC') {
        options.copyLink();
        return;
      }
      fireAndForget(
        copyEntityLink(publicPageLink(webBase(), options.documentId())),
        'artifact-share'
      );
    },
  };
}
