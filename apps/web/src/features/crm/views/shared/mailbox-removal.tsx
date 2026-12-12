import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { onElementConnect } from '@core/util/onElementConnect';
import { Key } from '@solid-primitives/keyed';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createUniqueId, Match, onCleanup, Show, Switch } from 'solid-js';
import {
  AddressBreak,
  TeamMemberRow,
} from '../../../settings/components/team-member-row';
import { ConnectAction, StatusDot } from '../../../settings/integration-ui';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from '../../../settings/primitives';
import {
  restoreMessage,
  trashDate,
  trashTime,
} from '../../components/mailbox-removal';
import type { CrmCapabilities, CrmQuery } from '../../context/crm-sources';
import {
  type RemovalRefusal,
  removalRecords,
  type SharedMailbox,
  type TrashCompany,
  type TrashContact,
  type TrashRecord,
  type TrashRemoval,
  type TrashRemovalDetail,
  trashCompanyName,
  trashContactName,
  unlistedTrashRecords,
} from '../../core/mailbox-removal';
import type { Pipeline } from '../../core/pipeline';
import type {
  RemovalPromptNotices,
  TrashRestore,
  TrashRestoreNotices,
} from '../../primitives/mailbox-removal';

type Feedback = {
  success(message: string): void;
  failure(message: string): void;
};

const isGone = (refusal: RemovalRefusal) =>
  refusal === 'unavailable' || refusal === 'permission';

/**
 * What a removal prompt tells the person. A member who stopped sharing hears
 * nothing when there was nothing to remove or the count could not be had for
 * a reason they cannot change.
 */
export function removalNotices(
  feedback: Feedback,
  audience: 'own' | 'admin'
): RemovalPromptNotices {
  return {
    removed: (done) =>
      feedback.success(
        t('crm.removalDone', {
          records: removalRecords(done.companies, done.contacts),
        })
      ),
    nothing: () => {
      if (audience === 'admin') feedback.success(t('crm.removalNothing'));
    },
    failed: (refusal, during) => {
      if (isGone(refusal)) {
        if (audience === 'admin' || during === 'remove')
          feedback.failure(t('crm.removalUnavailable'));
        return;
      }
      feedback.failure(
        during === 'count'
          ? t('crm.removalCheckFailed')
          : t('crm.removalFailed')
      );
    },
  };
}

export function restoreNotices(
  feedback: Feedback,
  deletionHint: () => string
): TrashRestoreNotices {
  return {
    restored: (done) => feedback.success(restoreMessage(done)),
    failed: (refusal) => {
      if (refusal === 'deletion_permission') {
        feedback.failure(deletionHint());
        return;
      }
      feedback.failure(
        isGone(refusal) ? t('crm.trashGone') : t('crm.trashRestoreFailed')
      );
    },
  };
}

/**
 * Who may restore a deletion: whoever holds the team's delete role. An admin
 * left out can only be missing the owner role, whatever settings were read.
 */
export function deletionRestorePermission(
  permissions: Pick<CrmCapabilities, 'permissions' | 'role'>
): string {
  return permissions.permissions().deleteRecords === 'owner' ||
    permissions.role() === 'admin'
    ? t('crm.trashRestorePermissionOwner')
    : t('crm.trashRestorePermission');
}

/** A query's rows, kept through a failed refetch; none while it first loads. */
function settled<T>(query: CrmQuery<T>): T | undefined {
  return query.isPending ? undefined : query.data;
}

function RetryRow(props: {
  message: string;
  query: Pick<CrmQuery<unknown>, 'refetch'>;
}) {
  return (
    <SettingsRow
      label={
        <span role="alert" class="text-failure">
          {props.message}
        </span>
      }
    >
      <Button
        variant="secondary"
        size="sm"
        onClick={() => fireAndForget(props.query.refetch(), 'crm')}
      >
        {t('crm.tryAgain')}
      </Button>
    </SettingsRow>
  );
}

/** The address, when the name isn't it, and whether the mailbox shares. */
function MailboxSummary(props: { mailbox: SharedMailbox; name: string }) {
  return (
    <span class="flex flex-wrap items-center gap-x-3 gap-y-0.5">
      <Show when={props.mailbox.email !== props.name}>
        <span class="min-w-0 break-words">
          <AddressBreak text={props.mailbox.email} />
        </span>
      </Show>
      <span class="inline-flex items-center gap-1.5 whitespace-nowrap">
        <span aria-hidden="true" class="inline-flex">
          <StatusDot
            state={props.mailbox.sharing ? 'connected' : 'disconnected'}
          />
        </span>
        {props.mailbox.isSharedInbox
          ? t('crm.sharedInboxSummary', {
              status: sharingStatus(props.mailbox),
            })
          : sharingStatus(props.mailbox)}
      </span>
    </span>
  );
}

function sharingStatus(mailbox: SharedMailbox) {
  return mailbox.sharing
    ? t('crm.sharedMailboxSharing')
    : t('crm.sharedMailboxStopped');
}

/**
 * A shared mailbox's Remove, which asks before removing what only that
 * mailbox added. It spins while the counts load.
 */
function RemoveMailboxAction(props: {
  mailbox: SharedMailbox;
  disabled: boolean;
  checking: boolean;
  onRemove: (opener: HTMLElement | undefined) => void;
}) {
  let button: HTMLButtonElement | undefined;
  return (
    <ConnectAction
      ref={(element) => {
        button = element;
      }}
      label={t('crm.sharedMailboxRemove')}
      ariaLabel={t('crm.sharedMailboxRemoveLabel', {
        mailbox: props.mailbox.email,
      })}
      variant="danger"
      disabled={props.disabled}
      loading={props.checking}
      onClick={() => props.onRemove(button)}
    />
  );
}

/**
 * Settings → CRM's Shared mailboxes: every mailbox that shares or has
 * shared, with its owner and its Remove. Hidden while there are none.
 */
export function SharedMailboxesSection(props: {
  query: CrmQuery<SharedMailbox[]>;
  userId: string | undefined;
  /** A person's display name, empty when it isn't known. */
  nameOf: (userId: string) => string;
  /** A removal is under way, so no other Remove starts one. */
  busy: boolean;
  /** The mailbox whose counts are loading. */
  checking: string | null;
  onRemove: (linkId: string, opener: HTMLElement | undefined) => void;
}) {
  const mailboxes = () => settled(props.query) ?? [];
  return (
    <Show
      when={
        props.query.isPending || props.query.isError || mailboxes().length > 0
      }
    >
      <SettingsSection title={t('crm.sharedMailboxesTitle')}>
        <Switch>
          <Match when={props.query.isPending}>
            <SettingsCard>
              <Skeleton.Root label="Loading mailboxes" class="m-4">
                <Skeleton.Box radius="xl" class="h-16 w-full" />
              </Skeleton.Root>
            </SettingsCard>
          </Match>
          <Match when={props.query.isError || mailboxes().length > 0}>
            <SettingsCard class="@container">
              <Show when={props.query.isError}>
                <RetryRow
                  message={t('crm.sharedMailboxesLoadFailed')}
                  query={props.query}
                />
              </Show>
              <Key each={mailboxes()} by="linkId">
                {(mailbox) => {
                  const name = () =>
                    mailbox().isSharedInbox
                      ? mailbox().email
                      : props.nameOf(mailbox().userId) || mailbox().email;
                  // Once per mailbox: when a removal changes the row, its
                  // Remove stays the element the prompt returns focus to.
                  const action = (
                    <RemoveMailboxAction
                      mailbox={mailbox()}
                      disabled={props.busy}
                      checking={props.checking === mailbox().linkId}
                      onRemove={(from) =>
                        props.onRemove(mailbox().linkId, from)
                      }
                    />
                  );
                  return (
                    <TeamMemberRow
                      userId={mailbox().userId}
                      name={name()}
                      isCurrentUser={
                        !mailbox().isSharedInbox &&
                        mailbox().userId === props.userId
                      }
                      isAgent={false}
                      summary={
                        <MailboxSummary mailbox={mailbox()} name={name()} />
                      }
                      menu={action}
                    />
                  );
                }}
              </Key>
            </SettingsCard>
          </Match>
        </Switch>
      </SettingsSection>
    </Show>
  );
}

/** What a removal's buttons act on, which two removals of one mailbox differ in. */
function removalLabel(removal: TrashRemoval, removedBy: string) {
  return {
    records: removalRecords(removal.companies, removal.contacts),
    mailbox: removal.mailbox ?? '',
    name: removedBy,
    removed: trashTime(removal.removedAt),
  };
}

function removalTitle(removal: TrashRemoval, removedBy: string) {
  return removal.mailbox === null
    ? t('crm.trashDeletedBy', { name: removedBy })
    : t('crm.trashFrom', { mailbox: removal.mailbox });
}

function removalSummary(removal: TrashRemoval, removedBy: string) {
  const parts = {
    records: removalRecords(removal.companies, removal.contacts),
    removed: trashDate(removal.removedAt),
    name: removedBy,
    purge: trashDate(removal.purgeAfter),
  };
  return removal.mailbox === null
    ? t('crm.trashDeletionSummary', parts)
    : t('crm.trashSummary', parts);
}

/** The viewer's own trashed pipelines in the Trash, each with its Restore. */
export type PipelineTrash = {
  query: CrmQuery<Pipeline[]>;
  /** A restore is under way, so no other starts. */
  busy: () => boolean;
  /** Resolves to whether the pipeline left the Trash. */
  restore: (pipeline: Pipeline) => Promise<boolean>;
};

/**
 * Settings → CRM's Trash: what removals took out of CRM, for 30 days, and the
 * pipelines the viewer trashed. An admin sees every removal, anyone else their
 * own. Hidden while empty.
 */
export function TrashSection(props: {
  query: CrmQuery<TrashRemoval[]>;
  pipelines: PipelineTrash;
  /** A person's display name, empty when it isn't known. */
  nameOf: (userId: string) => string;
  restore: TrashRestore;
  /** Why Restore is off on deletions, when it is. */
  deletionHint: () => string | undefined;
  onView: (removalId: string) => void;
  /** The removal whose page went back, whose View takes focus again. */
  viewed?: string;
}) {
  const removals = () => settled(props.query) ?? [];
  const pipelines = () => settled(props.pipelines.query) ?? [];
  const failedReads = {
    refetch: () =>
      Promise.all(
        [props.query, props.pipelines.query]
          .filter((query) => query.isError)
          .map((query) => query.refetch())
      ),
  };
  const pipelineRestores = new Map<string, HTMLButtonElement>();
  // Restore turns the buttons off, which drops focus, and takes its row away:
  // focus goes to the next pipeline's Restore, else the one before, or back to
  // the same Restore when the pipeline stayed, unless the person moved on.
  const restorePipeline = async (pipeline: Pipeline) => {
    const listed = pipelines();
    const at = listed.findIndex(({ id }) => id === pipeline.id);
    const neighbour = listed[at + 1] ?? listed[at - 1];
    const restored = await props.pipelines.restore(pipeline);
    const target = restored ? neighbour?.id : pipeline.id;
    const button = target ? pipelineRestores.get(target) : undefined;
    if (!button?.isConnected) return;
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    button.focus();
  };
  // Back unmounts what held focus, so its removal's View takes it once shown,
  // unless the person has moved focus elsewhere meanwhile.
  const refocus = (removalId: string, view: HTMLElement) => {
    if (props.viewed !== removalId) return;
    onElementConnect(view, () => {
      if (props.viewed !== removalId) return;
      const active = document.activeElement;
      if (active && active !== document.body && active.isConnected) return;
      view.focus();
    });
  };
  const hintId = createUniqueId();
  const hint = (removal: TrashRemoval) =>
    removal.kind === 'deletion' ? props.deletionHint() : undefined;
  return (
    <Show
      when={
        props.query.isError ||
        removals().length > 0 ||
        props.pipelines.query.isError ||
        pipelines().length > 0
      }
    >
      <SettingsSection title={t('crm.trashTitle')}>
        <SettingsCard class="@container">
          <Show when={props.query.isError || props.pipelines.query.isError}>
            <RetryRow message={t('crm.trashLoadFailed')} query={failedReads} />
          </Show>
          <Key each={removals()} by="id">
            {(removal) => (
              <SettingsRow
                label={
                  <span class="wrap-anywhere">
                    {removalTitle(removal(), props.nameOf(removal().removedBy))}
                  </span>
                }
                description={removalSummary(
                  removal(),
                  props.nameOf(removal().removedBy)
                )}
                stackOnNarrow
              >
                <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                  <Button
                    ref={(view) => refocus(removal().id, view)}
                    variant="ghost"
                    size="sm"
                    aria-label={t(
                      removal().mailbox === null
                        ? 'crm.trashDeletionViewLabel'
                        : 'crm.trashViewLabel',
                      removalLabel(removal(), props.nameOf(removal().removedBy))
                    )}
                    onClick={() => props.onView(removal().id)}
                  >
                    {t('crm.trashView')}
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={!!props.restore.busy() || !!hint(removal())}
                    tooltip={hint(removal())}
                    aria-describedby={hint(removal()) ? hintId : undefined}
                    aria-label={t(
                      removal().mailbox === null
                        ? 'crm.trashDeletionRestoreAllLabel'
                        : 'crm.trashRestoreAllLabel',
                      removalLabel(removal(), props.nameOf(removal().removedBy))
                    )}
                    onClick={() =>
                      fireAndForget(
                        props.restore.restore({ removalId: removal().id }),
                        'crm'
                      )
                    }
                  >
                    {t('crm.trashRestoreAll')}
                  </Button>
                </div>
              </SettingsRow>
            )}
          </Key>
          <Key each={pipelines()} by="id">
            {(pipeline) => (
              <SettingsRow
                label={<span class="wrap-anywhere">{pipeline().name}</span>}
                description={t('crm.trashPipelineSummary', {
                  trashed: trashDate(pipeline().trashedAt ?? ''),
                })}
                stackOnNarrow
              >
                <div class="flex flex-wrap gap-2 @[460px]:justify-end">
                  <Button
                    ref={(button) => {
                      const id = pipeline().id;
                      pipelineRestores.set(id, button);
                      onCleanup(() => pipelineRestores.delete(id));
                    }}
                    variant="secondary"
                    size="sm"
                    disabled={props.pipelines.busy()}
                    aria-label={t('crm.trashRestoreLabel', {
                      name: pipeline().name,
                    })}
                    onClick={() =>
                      fireAndForget(restorePipeline(pipeline()), 'crm')
                    }
                  >
                    {t('crm.trashRestore')}
                  </Button>
                </div>
              </SettingsRow>
            )}
          </Key>
        </SettingsCard>
        <Show
          when={
            removals().some((removal) => hint(removal)) && props.deletionHint()
          }
        >
          {(text) => (
            <span id={hintId} class="sr-only">
              {text()}
            </span>
          )}
        </Show>
      </SettingsSection>
    </Show>
  );
}

function companyDescription(company: TrashCompany) {
  return [
    company.name && company.domain ? company.domain : undefined,
    company.contacts > 0
      ? t('crm.removalPeople', { count: company.contacts })
      : undefined,
    company.hidden ? t('crm.trashArchived') : undefined,
  ]
    .filter((part) => part !== undefined)
    .join(' · ');
}

function contactDescription(contact: TrashContact) {
  return [
    contact.name && contact.email ? contact.email : undefined,
    contact.hidden ? t('crm.trashArchived') : undefined,
  ]
    .filter((part) => part !== undefined)
    .join(' · ');
}

function RestoreButton(props: {
  name: string;
  disabled: boolean;
  hint: string | undefined;
  hintId: string;
  onRestore: () => void;
}) {
  return (
    <Button
      variant="secondary"
      size="sm"
      disabled={props.disabled || !!props.hint}
      tooltip={props.hint}
      aria-describedby={props.hint ? props.hintId : undefined}
      aria-label={t('crm.trashRestoreLabel', { name: props.name })}
      onClick={props.onRestore}
    >
      {t('crm.trashRestore')}
    </Button>
  );
}

/**
 * One removal's records, each restorable on its own, and Restore all. A
 * company restores with its people in the same removal.
 */
export function TrashRemovalPage(props: {
  query: CrmQuery<TrashRemovalDetail | null>;
  /** A person's display name, empty when it isn't known. */
  nameOf: (userId: string) => string;
  restore: TrashRestore;
  /** Why Restore is off on deletions, when it is. */
  deletionHint: () => string | undefined;
  onBack: () => void;
  backRef?: (element: HTMLButtonElement) => void;
  /** After a restore that leaves nothing of the removal in the Trash. */
  onRestored: () => void;
}) {
  const detail = () => settled(props.query);
  const hintId = createUniqueId();
  const hint = () =>
    detail()?.removal.kind === 'deletion' ? props.deletionHint() : undefined;
  let closed = false;
  onCleanup(() => {
    closed = true;
  });
  const restore = async (records?: TrashRecord[]) => {
    const removal = detail()?.removal;
    if (!removal) return;
    const done = await props.restore.restore({
      removalId: removal.id,
      records,
    });
    if (closed) return;
    if (done && (!records || (done.counted && done.remaining === 0)))
      props.onRestored();
  };
  const busy = () => !!props.restore.busy();
  const title = () => {
    const removal = detail()?.removal;
    return removal
      ? removalTitle(removal, props.nameOf(removal.removedBy))
      : t('crm.trashTitle');
  };
  return (
    <SettingsPage
      title={title()}
      description={
        detail()
          ? t('crm.trashDetailDescription', {
              records: removalRecords(
                detail()?.removal.companies ?? 0,
                detail()?.removal.contacts ?? 0
              ),
              purge: trashDate(detail()?.removal.purgeAfter ?? ''),
            })
          : undefined
      }
      onBack={props.onBack}
      backLabel="CRM"
      backRef={props.backRef}
      showTitleInSheet
      actions={
        <Show when={detail()}>
          <Button
            variant="secondary"
            size="sm"
            disabled={busy() || !!hint()}
            tooltip={hint()}
            aria-describedby={hint() ? hintId : undefined}
            onClick={() => fireAndForget(restore(), 'crm')}
          >
            {t('crm.trashRestoreAll')}
          </Button>
          <Show when={hint()}>
            {(text) => (
              <span id={hintId} class="sr-only">
                {text()}
              </span>
            )}
          </Show>
        </Show>
      }
    >
      <Switch>
        <Match when={props.query.isPending}>
          <SettingsSection>
            <SettingsCard>
              <Skeleton.Root label="Loading mailboxes" class="m-4">
                <Skeleton.Box radius="xl" class="h-16 w-full" />
              </Skeleton.Root>
            </SettingsCard>
          </SettingsSection>
        </Match>
        <Match when={detail() === null}>
          <SettingsSection>
            <p role="alert" class="text-sm text-failure">
              {t('crm.trashGone')}
            </p>
          </SettingsSection>
        </Match>
        <Match when={props.query.isError && !detail()}>
          <SettingsSection>
            <SettingsCard>
              <RetryRow
                message={t('crm.trashLoadFailed')}
                query={props.query}
              />
            </SettingsCard>
          </SettingsSection>
        </Match>
        <Match when={detail()}>
          {(detail) => (
            <>
              <Show when={props.query.isError}>
                <SettingsSection>
                  <SettingsCard>
                    <RetryRow
                      message={t('crm.trashLoadFailed')}
                      query={props.query}
                    />
                  </SettingsCard>
                </SettingsSection>
              </Show>
              <Show when={detail().companies.length > 0}>
                <SettingsSection title={t('crm.trashCompanies')}>
                  <SettingsCard class="@container">
                    <Key each={detail().companies} by="id">
                      {(company) => (
                        <SettingsRow
                          label={
                            <span class="wrap-anywhere">
                              {trashCompanyName(company())}
                            </span>
                          }
                          description={companyDescription(company())}
                        >
                          <RestoreButton
                            name={trashCompanyName(company())}
                            disabled={busy()}
                            hint={hint()}
                            hintId={hintId}
                            onRestore={() =>
                              fireAndForget(
                                restore([
                                  { type: 'company', id: company().id },
                                ]),
                                'crm'
                              )
                            }
                          />
                        </SettingsRow>
                      )}
                    </Key>
                  </SettingsCard>
                </SettingsSection>
              </Show>
              <Show when={detail().contacts.length > 0}>
                <SettingsSection title={t('crm.trashPeople')}>
                  <SettingsCard class="@container">
                    <Key each={detail().contacts} by="id">
                      {(contact) => (
                        <SettingsRow
                          label={
                            <span class="wrap-anywhere">
                              {trashContactName(contact())}
                            </span>
                          }
                          description={contactDescription(contact())}
                        >
                          <RestoreButton
                            name={trashContactName(contact())}
                            disabled={busy()}
                            hint={hint()}
                            hintId={hintId}
                            onRestore={() =>
                              fireAndForget(
                                restore([
                                  { type: 'contact', id: contact().id },
                                ]),
                                'crm'
                              )
                            }
                          />
                        </SettingsRow>
                      )}
                    </Key>
                  </SettingsCard>
                </SettingsSection>
              </Show>
              <Show when={unlistedTrashRecords(detail()) > 0}>
                <p class="text-sm text-ink-muted">
                  {t('crm.trashUnlisted', {
                    count: unlistedTrashRecords(detail()),
                  })}
                </p>
              </Show>
            </>
          )}
        </Match>
      </Switch>
    </SettingsPage>
  );
}
