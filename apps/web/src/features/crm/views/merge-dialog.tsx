import { formatLocale, t } from '@app/lib/i18n';
import { CrmRecordIcon } from '@core/component/CrmRecordIcon';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  createBrowserOfflineSignal,
  deviceLooksOffline,
} from '@core/util/connectivity';
import { deferredGate } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSelectionAnchor } from '@core/util/selection-anchor';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import GlobeIcon from '@icon/system/regular/globe.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import {
  Badge,
  Button,
  Card,
  Checkbox,
  Dialog,
  InlineCheckbox,
  Input,
  RadioGroup,
  Skeleton,
  Spinner,
} from '@ui';
import { ActionDialogShell } from '@ui/components/ActionDialogShell';
import {
  type Accessor,
  type Component,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import { useCrmContext } from '../context/crm-context';
import { linkedinLinkLabel } from '../core/contact';
import {
  candidateDetail,
  chooseKept,
  keepListedOrder,
  keptChoices,
  MAX_MERGE_SOURCES,
  type MergeBlock,
  type MergeCandidate,
  type MergeOtherCompanyPerson,
  type MergePeopleGroup,
  type MergePeopleMerges,
  type MergePeopleReview,
  type MergeRecord,
  type MergeRecordType,
  type MergeRefusal,
  type MergeReview,
  type MergeSameAddressPerson,
  type MergeSharingChoice,
  mergeName,
  peopleChoices,
  peopleGroupKey,
  resolvingPeopleMerges,
  sameCandidate,
  sharedAddressFirst,
  sharingChoices,
} from '../core/merge';

export type MergeDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  recordType: MergeRecordType;
  /** The records the merge starts with; one means "merge with…". */
  records: MergeCandidate[];
  onMerged: (merge: { survivor: MergeRecord; merged: MergeRecord[] }) => void;
  /** Closed while the merge waits to be sent; it still runs. */
  onClosedWhileHeld?: () => void;
  /** Why a merge closed while it waited didn't finish, once it answers. */
  onClosedMergeFailed: (message: string) => void;
  /**
   * Puts focus back once the dialog has closed, with the record that stays
   * when it closed on a merge.
   */
  returnFocus?: (keptId: string | undefined) => void;
};

type Step = 'pick' | 'keep' | 'review';

/** A confirm runs, and the mutation queue may hold it to send later. */
type CommitState = 'idle' | 'sending' | 'held';

/**
 * How long a merge held while online waits before the dialog says so and can
 * be closed. A merge behind another queued write goes within moments.
 */
const HELD_ONLINE_NOTICE_MS = 2000;

type ReviewState =
  | { t: 'loading' }
  | {
      t: 'ready';
      review: MergeReview;
      survivor: MergeRecord;
      sources: MergeRecord[];
      /** One per review: a retry of its commit sends it again. */
      requestKey: string;
    }
  | { t: 'refused'; refusal: MergeRefusal };

/** The words and marks that differ between merging companies and people. */
type MergeCopy = {
  entityType: 'crm_company' | 'crm_contact';
  IdentifierIcon: Component<{ class?: string }>;
  pickTitle: () => string;
  pickDescription: (name: string) => string;
  searchLabel: () => string;
  searchPlaceholder: () => string;
  noMatches: () => string;
  searchFailed: () => string;
  tooMany: (count: number) => string;
  keepTitle: () => string;
  keepDescription: () => string;
  keepLabel: () => string;
  reviewDescription: (count: number, names: string, name: string) => string;
  identifiers: () => string;
  movesNothing: () => string;
  sharingDescription: (count: number) => string;
  confirm: (count: number) => string;
  blockedTitle: () => string;
  refusePermission: () => string;
  refuseUnavailable: () => string;
  refuseMissing: () => string;
  refuseArchived: () => string;
  refuseMerged: () => string;
  refuseGeneric: () => string;
};

const COPY: Record<MergeRecordType, MergeCopy> = {
  company: {
    entityType: 'crm_company',
    IdentifierIcon: GlobeIcon,
    pickTitle: () => t('crm.mergePickTitle'),
    pickDescription: (name) => t('crm.mergePickDescription', { name }),
    searchLabel: () => t('crm.mergeSearchLabel'),
    searchPlaceholder: () => t('crm.mergeSearchPlaceholder'),
    noMatches: () => t('crm.mergeNoMatches'),
    searchFailed: () => t('crm.mergeSearchFailed'),
    tooMany: (count) => t('crm.mergeTooMany', { count }),
    keepTitle: () => t('crm.mergeKeepTitle'),
    keepDescription: () => t('crm.mergeKeepDescription'),
    keepLabel: () => t('crm.mergeKeepLabel'),
    reviewDescription: (count, names, name) =>
      t('crm.mergeReviewDescription', { count, names, name }),
    identifiers: () => t('crm.mergeDomains'),
    movesNothing: () => t('crm.mergeMovesNothing'),
    sharingDescription: (count) => t('crm.mergeSharingDescription', { count }),
    confirm: (count) => t('crm.mergeConfirm', { count }),
    blockedTitle: () => t('crm.mergeBlockedTitle'),
    refusePermission: () => t('crm.mergeRefusePermission'),
    refuseUnavailable: () => t('crm.mergeRefuseUnavailable'),
    refuseMissing: () => t('crm.mergeRefuseMissing'),
    refuseArchived: () => t('crm.mergeRefuseArchived'),
    refuseMerged: () => t('crm.mergeRefuseMerged'),
    refuseGeneric: () => t('crm.mergeRefuseGeneric'),
  },
  contact: {
    entityType: 'crm_contact',
    IdentifierIcon: EnvelopeIcon,
    pickTitle: () => t('crm.mergePeoplePickTitle'),
    pickDescription: (name) => t('crm.mergePeoplePickDescription', { name }),
    searchLabel: () => t('crm.mergePeopleSearchLabel'),
    searchPlaceholder: () => t('crm.mergePeopleSearchPlaceholder'),
    noMatches: () => t('crm.mergePeopleNoMatches'),
    searchFailed: () => t('crm.mergePeopleSearchFailed'),
    tooMany: (count) => t('crm.mergePeopleTooMany', { count }),
    keepTitle: () => t('crm.mergePeopleKeepTitle'),
    keepDescription: () => t('crm.mergePeopleKeepDescription'),
    keepLabel: () => t('crm.mergePeopleKeepLabel'),
    reviewDescription: (count, names, name) =>
      t('crm.mergePeopleReviewDescription', { count, names, name }),
    identifiers: () => t('crm.mergeAddresses'),
    movesNothing: () => t('crm.mergePeopleMovesNothing'),
    sharingDescription: (count) =>
      t('crm.mergePeopleSharingDescription', { count }),
    confirm: (count) => t('crm.mergePeopleConfirm', { count }),
    blockedTitle: () => t('crm.mergePeopleBlockedTitle'),
    refusePermission: () => t('crm.mergePeopleRefusePermission'),
    refuseUnavailable: () => t('crm.mergePeopleRefuseUnavailable'),
    refuseMissing: () => t('crm.mergePeopleRefuseMissing'),
    refuseArchived: () => t('crm.mergePeopleRefuseArchived'),
    refuseMerged: () => t('crm.mergePeopleRefuseMerged'),
    refuseGeneric: () => t('crm.mergePeopleRefuseGeneric'),
  },
};

function joinNames(names: string[]): string {
  return new Intl.ListFormat(formatLocale(), {
    style: 'long',
    type: 'conjunction',
  }).format(names);
}

function refusalText(refusal: MergeRefusal, copy: MergeCopy): string {
  return (
    match(refusal.code)
      .with('merge_permission_required', () => copy.refusePermission())
      .with('merge_unavailable', () => copy.refuseUnavailable())
      .with('merge_availability_unknown', () =>
        t('crm.mergeAvailabilityUnknown')
      )
      // Only a review reaches here without an answer; a commit keeps its review.
      .with('merge_unconfirmed', () => t('crm.mergeReviewUnanswered'))
      .with('record_unavailable', () => copy.refuseMissing())
      .with('record_hidden', () => copy.refuseArchived())
      .with('record_already_merged', () => copy.refuseMerged())
      .with('merge_sharing_rules_too_large', () => t('crm.mergeRefuseTooLarge'))
      .otherwise(() => copy.refuseGeneric())
  );
}

/** Why a merge didn't finish, told after its dialog has closed. */
function closedRefusalText(
  refusal: MergeRefusal,
  copy: MergeCopy,
  name: string
): string {
  const notFinished = (reason: string) =>
    t('crm.mergeNotFinished', { name, reason });
  return match(refusal.code)
    .with('merge_unconfirmed', () => t('crm.mergeUnconfirmedClosed', { name }))
    .with('merge_preview_stale', () => notFinished(t('crm.mergeStaleClosed')))
    .otherwise(() => notFinished(refusalText(refusal, copy)));
}

/**
 * Merging duplicate companies or people into the one that stays: pick the
 * others when the merge starts from one, choose the one to keep, then confirm
 * the server's review. A review that went stale is fetched again.
 */
export function MergeDialog(props: MergeDialogProps) {
  const context = useCrmContext();
  const commands = context.createMergeCommands(props.recordType);
  const valueLabel = context.createPropertyValueLabel();
  const restoreContact = context.hideContact();
  const copy = COPY[props.recordType];
  const startsFromOne = props.records.length < 2;
  const [step, setStep] = createSignal<Step>(startsFromOne ? 'pick' : 'keep');
  const [picked, setPicked] = createSignal<MergeCandidate[]>(props.records);
  const [keepId, setKeepId] = createSignal<string>();
  const [review, setReview] = createSignal<ReviewState>({ t: 'loading' });
  const [sharing, setSharing] = createSignal<MergeSharingChoice>('keep');
  // The choice an unconfirmed commit sent: a retry under its request key has
  // to send the same command, so the choice stays until a new review.
  const [attempted, setAttempted] = createSignal<MergeSharingChoice>();
  // Whom each group of people sharing an address keeps, by group, as chosen
  // in this review, and what their merges do with teammates' sharing.
  const [keepPeople, setKeepPeople] = createSignal<Record<string, string>>({});
  const [peopleSharing, setPeopleSharing] = createSignal<
    Record<string, MergeSharingChoice>
  >({});
  // A new choice of whom to keep is being reviewed; the review shown stays.
  const [reviewing, setReviewing] = createSignal(false);
  const [restoring, setRestoring] = createSignal(false);
  const [notice, setNotice] = createSignal<string>();
  // A merge the mutation queue holds (offline, during a cache owner handoff,
  // behind other queued writes) is sent later and runs once. The dialog can
  // close meanwhile; the answer still reaches the person.
  const [commit, setCommit] = createSignal<CommitState>('idle');
  const pending = () => commit() !== 'idle';
  const heldAWhile = deferredGate(
    () => commit() === 'held',
    HELD_ONLINE_NOTICE_MS
  );
  const browserOffline = createBrowserOfflineSignal();
  // The browser's events only prompt a fresh look; the native monitor decides
  // when it knows, as deviceLooksOffline does.
  const offline = () => {
    browserOffline();
    return deviceLooksOffline();
  };
  // Once a confirm can be closed it stays closable until it answers, so
  // reconnecting before the held delay doesn't take Close away again.
  const waiting = createMemo(
    (was: boolean) => pending() && (was || offline() || heldAWhile()),
    false
  );
  const waitingNotice = () =>
    offline() ? t('crm.mergeWaitingForConnection') : t('crm.mergeHeld');
  let closedWhileWaiting = false;
  let mergedInto: string | undefined;
  let reviewGeneration = 0;
  // Each time the dialog opens or closes: a restore answered after the dialog
  // closed belongs to a review no longer shown.
  let opening = 0;
  createEffect(
    on(
      () => props.open,
      () => {
        opening += 1;
      },
      { defer: true }
    )
  );
  let shell: HTMLDivElement | undefined;
  let confirmButton: HTMLButtonElement | undefined;

  // Each step replaces the control that had focus, which would leave it on the
  // page behind the dialog. The next step's main control takes it instead:
  // the search, the record kept, Try again or Close, a ready review's Back
  // (never the merge itself), and the merge when its review stays for another
  // try. Phone sheets keep focus on themselves, and on touch a search field
  // would raise the keyboard, so the dialog takes focus instead.
  const focusSoon = (target: () => HTMLElement | null | undefined) => {
    if (isMobile()) return;
    queueMicrotask(() => {
      const element = target() ?? shell;
      if (!element || element === document.activeElement) return;
      const typing =
        element instanceof HTMLInputElement &&
        element.type !== 'radio' &&
        element.type !== 'checkbox';
      (typing && isTouchDevice() ? shell : element)?.focus();
    });
  };
  const stepControl = () => {
    if (!shell) return null;
    const marked = (selector: string) =>
      shell?.querySelector<HTMLElement>(`${selector}:not(:disabled)`);
    return (
      marked('[data-merge-focus="primary"]') ??
      marked('[data-merge-focus]') ??
      (step() === 'keep'
        ? (marked('input[type=radio]:checked') ?? marked('input[type=radio]'))
        : null)
    );
  };
  const focusStep = () => focusSoon(stepControl);
  /** After a control that had focus goes away, focus returns to the step. */
  const recoverFocus = (fallback = stepControl) =>
    focusSoon(() => {
      const current = document.activeElement;
      return current instanceof HTMLElement &&
        shell?.contains(current) &&
        !current.matches(':disabled')
        ? current
        : fallback();
    });
  const toStep = (next: Step) => {
    setStep(next);
    focusStep();
  };

  const survivor = () => picked().find((record) => record.id === keepId());
  const sources = () => picked().filter((record) => record.id !== keepId());
  const tooMany = () => picked().length > MAX_MERGE_SOURCES + 1;

  /**
   * Review the merge. `inPlace` reviews a new choice of whom a group keeps
   * while the review on screen stays; `focusTarget` takes focus once the
   * review shows.
   */
  const load = async (inPlace = false, focusTarget = stepControl) => {
    const kept = survivor();
    if (!kept) return;
    const merged = sources();
    // Only the latest review counts: an earlier one may answer last.
    const generation = ++reviewGeneration;
    if (inPlace) setReviewing(true);
    else setReview({ t: 'loading' });
    const chosen = Object.values(keepPeople());
    const answer = await commands.review({
      survivorId: kept.id,
      sourceIds: merged.map((source) => source.id),
      ...(chosen.length > 0 ? { keepPeople: chosen } : {}),
    });
    if (generation !== reviewGeneration) return;
    setReviewing(false);
    // Someone who went back while it loaded keeps their focus.
    const shown = step() === 'review' && !inPlace;
    if (!answer.ok) {
      setReview({ t: 'refused', refusal: answer.refusal });
      if (step() === 'review') focusSoon(focusTarget);
      return;
    }
    setAttempted(undefined);
    const groups = answer.value.peopleMerges?.groups ?? [];
    setKeepPeople(keptChoices(keepPeople(), groups));
    if (answer.value.sharingRules && !answer.value.sharingRules.keepFits)
      setSharing('stop');
    // A group whose teammates' sharing can't be kept stops it.
    const stopped = Object.fromEntries(
      groups
        .filter((group) => group.review?.sharingRules?.keepFits === false)
        .map((group) => [peopleGroupKey(group), 'stop' as const])
    );
    setPeopleSharing({
      ...sharingChoices(peopleSharing(), groups),
      ...stopped,
    });
    setReview({
      t: 'ready',
      review: answer.value,
      survivor: kept,
      sources: merged,
      requestKey: crypto.randomUUID(),
    });
    if (shown) focusSoon(focusTarget);
  };

  const openReview = () => {
    setNotice(undefined);
    setKeepPeople({});
    setPeopleSharing({});
    toStep('review');
    fireAndForget(load(), 'crm');
  };

  const restorePeople = async (
    people: ArchivedPerson[],
    button: HTMLElement
  ) => {
    if (restoring() || pending()) return;
    const started = opening;
    setRestoring(true);
    setNotice(undefined);
    const results = await Promise.allSettled(
      people.map((person) =>
        restoreContact.mutateAsync({
          contactId: person.contactId,
          hidden: false,
        })
      )
    );
    setRestoring(false);
    if (!props.open || started !== opening) return;
    const refused = people.filter(
      (_, index) => results[index]?.status === 'rejected'
    );
    if (refused.length > 0) {
      setNotice(
        t('crm.mergeRestoreFailed', {
          names: joinNames(refused.map((person) => person.name)),
        })
      );
      recoverFocus(() => (button.isConnected ? button : stepControl()));
    }
    if (refused.length === people.length) return;
    // The review that follows still blocks on the people refused, with
    // Restore for them; that Restore takes focus, as the one pressed would.
    await load(false, refused.length > 0 ? restoreFor(refused) : stepControl);
  };
  const restoreFor = (people: ArchivedPerson[]) => () =>
    [
      ...(shell?.querySelectorAll<HTMLElement>(
        '[data-merge-restore]:not(:disabled)'
      ) ?? []),
    ].find((restore) =>
      restore.dataset.mergeRestore
        ?.split(' ')
        .some((id) => people.some((person) => person.contactId === id))
    ) ?? stepControl();

  const keepFor = (group: MergePeopleGroup) =>
    keepPeople()[peopleGroupKey(group)] ?? group.keep;
  const sharingFor = (group: MergePeopleGroup) =>
    peopleSharing()[peopleGroupKey(group)] ?? 'keep';
  const chooseKeep = (group: MergePeopleGroup, contactId: string) => {
    if (contactId === keepFor(group)) return;
    setKeepPeople(chooseKept(keepPeople(), group, contactId));
    fireAndForget(load(true), 'crm');
  };

  const merge = async () => {
    const current = review();
    if (current.t !== 'ready' || pending() || reviewing()) return;
    closedWhileWaiting = false;
    setCommit('sending');
    setNotice(undefined);
    // The confirm is disabled while it runs, so focus waits on the dialog.
    focusSoon(() => shell);
    const sharingRules = attempted() ?? sharing();
    const groups = resolvingPeopleMerges(current.review);
    const answer = await commands.commit(
      {
        survivorId: current.survivor.id,
        sourceIds: current.sources.map((source) => source.id),
        revision: current.review.revision,
        requestKey: current.requestKey,
        sharingRules,
        ...(groups ? { people: peopleChoices(groups, sharingFor) } : {}),
      },
      () => setCommit('held')
    );
    setCommit('idle');
    // Closed while it waited for the connection: the host announces the
    // answer, as it announces every finished merge.
    if (closedWhileWaiting) {
      if (answer.ok)
        props.onMerged({
          survivor: current.review.survivor,
          merged: current.review.sources,
        });
      else
        props.onClosedMergeFailed(
          closedRefusalText(
            answer.refusal,
            copy,
            mergeName(current.review.survivor)
          )
        );
      return;
    }
    if (answer.ok) {
      mergedInto = current.survivor.id;
      props.onOpenChange(false);
      props.onMerged({
        survivor: current.review.survivor,
        merged: current.review.sources,
      });
      return;
    }
    if (answer.refusal.code === 'merge_preview_stale') {
      setNotice(t('crm.mergeStale'));
      await load();
      return;
    }
    // Nothing ran this time: the review stays for another try under the same
    // key. An earlier unconfirmed try may still have merged, so its notice stays.
    if (answer.refusal.code === 'merge_availability_unknown') {
      setNotice(
        attempted() === undefined
          ? t('crm.mergeAvailabilityUnknown')
          : t('crm.mergeUnconfirmed')
      );
      focusSoon(() => confirmButton);
      return;
    }
    // The merge may have gone through: merging again sends the same key,
    // which answers with the first result instead of merging twice.
    if (answer.refusal.code === 'merge_unconfirmed') {
      setAttempted(sharingRules);
      setNotice(t('crm.mergeUnconfirmed'));
      focusSoon(() => confirmButton);
      return;
    }
    setReview({ t: 'refused', refusal: answer.refusal });
    focusStep();
  };

  const close = () => {
    if (pending() && !waiting()) return;
    if (pending()) {
      closedWhileWaiting = true;
      props.onClosedWhileHeld?.();
    }
    props.onOpenChange(false);
  };
  // Escape goes back a step as Back does, and closes only from the first step
  // or while a held confirm offers Close; a confirm running online stays.
  const escapeTo = (): Step | 'stay' | undefined =>
    match(step())
      .with('review', () => {
        if (waiting()) return undefined;
        return pending() ? 'stay' : 'keep';
      })
      .with('keep', () => (startsFromOne ? 'pick' : undefined))
      .with('pick', () => undefined)
      .exhaustive();
  const retryableReview = () => {
    const current = review();
    return (
      current.t === 'refused' &&
      (current.refusal.code === 'merge_availability_unknown' ||
        current.refusal.code === 'merge_unconfirmed')
    );
  };
  const size = () => (isMobile() ? 'xl' : 'md');
  // A same-address block its people merges resolve doesn't stop the merge.
  const ready = () => {
    const current = review();
    if (current.t !== 'ready') return;
    return !current.review.blocked || resolvingPeopleMerges(current.review)
      ? current.review
      : undefined;
  };
  const companyName = (id: string) => {
    const current = review();
    const company =
      current.t === 'ready'
        ? [current.review.survivor, ...current.review.sources].find(
            (record) => record.id === id
          )
        : undefined;
    return company
      ? mergeName(company)
      : (picked().find((record) => record.id === id)?.name ?? '');
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => !open && close()}
      onEscapeKeyDown={(event) => {
        if (event.defaultPrevented) return;
        // A held Escape steps back once, never on through the steps.
        if (event.repeat) {
          event.preventDefault();
          return;
        }
        const to = escapeTo();
        if (to === undefined) return;
        event.preventDefault();
        if (to !== 'stay') toStep(to);
      }}
      // A modal dialog returns focus only to its trigger, and a merge opens
      // from a menu item or a toolbar button: without this, focus falls to the
      // page.
      onCloseAutoFocus={(event) => {
        if (isMobile() || !props.returnFocus) return;
        event.preventDefault();
        props.returnFocus(mergedInto);
      }}
      position="center"
      visibleScrim
      class="w-140"
    >
      <ActionDialogShell
        ref={(element: HTMLDivElement) => {
          shell = element;
        }}
        tabIndex={-1}
        class="max-h-[80dvh] outline-none"
      >
        <ActionDialogShell.Body class="space-y-4">
          <Switch>
            <Match when={step() === 'pick'}>
              <PickStep
                recordType={props.recordType}
                copy={copy}
                start={props.records[0]}
                picked={picked()}
                onToggle={(record, on) =>
                  setPicked((current) =>
                    on
                      ? [...current, record]
                      : current.filter((other) => other.id !== record.id)
                  )
                }
                tooMany={tooMany()}
                onListSettled={recoverFocus}
              />
            </Match>
            <Match when={step() === 'keep'}>
              <ActionDialogShell.Header>
                <ActionDialogShell.Title>
                  {copy.keepTitle()}
                </ActionDialogShell.Title>
                <ActionDialogShell.Description>
                  {copy.keepDescription()}
                </ActionDialogShell.Description>
              </ActionDialogShell.Header>
              <RadioGroup
                variant="cards"
                size="md"
                aria-label={copy.keepLabel()}
                class="grid grid-cols-1 gap-2"
                value={keepId()}
                onChange={setKeepId}
              >
                <For each={picked()}>
                  {(record) => (
                    <RadioGroup.Item value={record.id}>
                      <RadioGroup.ItemControl class="mt-0.5" />
                      <RadioGroup.ItemLabel class="min-w-0 flex-1">
                        <CandidateLine
                          recordType={props.recordType}
                          candidate={record}
                        />
                      </RadioGroup.ItemLabel>
                    </RadioGroup.Item>
                  )}
                </For>
              </RadioGroup>
            </Match>
            <Match when={step() === 'review'}>
              <ActionDialogShell.Header>
                <ActionDialogShell.Title>
                  {t('crm.mergeReviewTitle', { name: survivor()?.name ?? '' })}
                </ActionDialogShell.Title>
                <Show when={ready()}>
                  {(current) => (
                    <ActionDialogShell.Description>
                      {copy.reviewDescription(
                        current().sources.length,
                        joinNames(current().sources.map(mergeName)),
                        mergeName(current().survivor)
                      )}
                    </ActionDialogShell.Description>
                  )}
                </Show>
              </ActionDialogShell.Header>
              <Show when={waiting() ? waitingNotice() : notice()}>
                {(text) => (
                  <p class="text-sm text-ink-muted" role="status">
                    {text()}
                  </p>
                )}
              </Show>
              <Switch>
                <Match when={review().t === 'loading'}>
                  <div class="flex h-40 items-center justify-center">
                    <Spinner size="md" />
                  </div>
                </Match>
                <Match
                  when={(() => {
                    const current = review();
                    return current.t === 'refused'
                      ? current.refusal
                      : undefined;
                  })()}
                >
                  {(refusal) => (
                    <Show
                      when={refusal().blocked}
                      fallback={
                        <Refusal title={refusalText(refusal(), copy)}>
                          {/* An unconfirmed confirm may have merged already. */}
                          <Show when={attempted() === undefined}>
                            <p>{t('crm.mergeNothingChanged')}</p>
                          </Show>
                        </Refusal>
                      }
                    >
                      {(block) => (
                        <Blocked
                          block={block()}
                          copy={copy}
                          records={picked()}
                        />
                      )}
                    </Show>
                  )}
                </Match>
                <Match
                  when={(() => {
                    const current = review();
                    return current.t === 'ready' &&
                      current.review.blocked &&
                      !resolvingPeopleMerges(current.review)
                      ? {
                          block: current.review.blocked,
                          peopleMerges: current.review.peopleMerges,
                        }
                      : undefined;
                  })()}
                >
                  {(blocked) => (
                    <Blocked
                      block={blocked().block}
                      copy={copy}
                      records={picked()}
                      peopleMerges={blocked().peopleMerges}
                      restore={{
                        restoring: restoring(),
                        busy: restoring() || pending(),
                        run: (people, button) =>
                          fireAndForget(restorePeople(people, button), 'crm'),
                      }}
                    />
                  )}
                </Match>
                <Match when={ready()}>
                  {(current) => (
                    <ReviewBody
                      copy={copy}
                      review={current()}
                      survivor={mergeName(current().survivor)}
                      sharing={attempted() ?? sharing()}
                      sharingLocked={attempted() !== undefined}
                      onSharing={setSharing}
                      valueLabel={valueLabel}
                      people={
                        <Show when={resolvingPeopleMerges(current())}>
                          {(groups) => (
                            <PeopleGroups
                              groups={groups()}
                              keep={keepFor}
                              companyName={companyName}
                              sharing={sharingFor}
                              locked={attempted() !== undefined || pending()}
                              busy={reviewing()}
                              onKeep={chooseKeep}
                              onSharing={(group, choice) =>
                                setPeopleSharing({
                                  ...peopleSharing(),
                                  [peopleGroupKey(group)]: choice,
                                })
                              }
                              valueLabel={valueLabel}
                            />
                          )}
                        </Show>
                      }
                    />
                  )}
                </Match>
              </Switch>
            </Match>
          </Switch>
        </ActionDialogShell.Body>
        <ActionDialogShell.Footer>
          <Switch>
            <Match when={step() === 'pick'}>
              <Button variant="ghost" size={size()} onClick={close}>
                {t('common.cancel')}
              </Button>
              <Button
                variant="primary"
                size={size()}
                disabled={picked().length < 2 || tooMany()}
                onClick={() => toStep('keep')}
              >
                {t('crm.mergeContinue')}
              </Button>
            </Match>
            <Match when={step() === 'keep'}>
              <Button
                variant="ghost"
                size={size()}
                onClick={() => (startsFromOne ? toStep('pick') : close())}
              >
                {startsFromOne ? t('common.back') : t('common.cancel')}
              </Button>
              <Button
                variant="primary"
                size={size()}
                disabled={!survivor() || tooMany()}
                onClick={openReview}
              >
                {t('crm.mergeReviewAction')}
              </Button>
            </Match>
            <Match when={step() === 'review'}>
              <Show
                when={waiting()}
                fallback={
                  <Button
                    variant="ghost"
                    size={size()}
                    disabled={pending()}
                    data-merge-focus
                    onClick={() => toStep('keep')}
                  >
                    {t('common.back')}
                  </Button>
                }
              >
                <Button
                  variant="ghost"
                  size={size()}
                  data-merge-focus="primary"
                  onClick={close}
                >
                  {t('common.close')}
                </Button>
              </Show>
              <Show
                when={ready() || review().t === 'loading'}
                fallback={
                  <Show
                    when={retryableReview()}
                    fallback={
                      <Button
                        variant="primary"
                        size={size()}
                        data-merge-focus="primary"
                        onClick={close}
                      >
                        {t('common.close')}
                      </Button>
                    }
                  >
                    <Button
                      variant="primary"
                      size={size()}
                      data-merge-focus="primary"
                      onClick={openReview}
                    >
                      {t('crm.tryAgain')}
                    </Button>
                  </Show>
                }
              >
                <Button
                  ref={confirmButton}
                  variant="danger"
                  size={size()}
                  disabled={!ready() || pending() || reviewing()}
                  onClick={() => fireAndForget(merge(), 'crm')}
                >
                  <Show when={pending()}>
                    <Spinner size="sm" decorative />
                  </Show>
                  {pending()
                    ? t('crm.mergeMerging')
                    : copy.confirm(picked().length)}
                </Button>
              </Show>
            </Match>
          </Switch>
        </ActionDialogShell.Footer>
      </ActionDialogShell>
    </Dialog>
  );
}

function CandidateLine(props: {
  recordType: MergeRecordType;
  candidate: MergeCandidate;
}) {
  const detail = () => candidateDetail(props.recordType, props.candidate);
  return (
    <span class="flex min-w-0 flex-1 flex-col gap-0.5">
      <span class="flex min-w-0 items-center gap-1.5 text-sm font-medium text-ink">
        <CrmRecordIcon
          recordId={props.candidate.id}
          targetType={COPY[props.recordType].entityType}
          size="xs"
          class="shrink-0"
        />
        <span class="min-w-0 truncate">{props.candidate.name}</span>
      </span>
      {/* It wraps rather than cutting off the company that tells namesakes
        apart on a narrow screen. */}
      <Show when={detail()}>
        <span class="break-words text-xs text-ink-muted">{detail()}</span>
      </Show>
    </span>
  );
}

type PickSource = {
  /** The records that match `search`; the most recent ones while it's empty. */
  matches: Accessor<MergeCandidate[]>;
  loading: () => boolean;
  /** The records to list first are still on their way. */
  firstLoading: () => boolean;
  hasMore: () => boolean;
  loadingMore: () => boolean;
  loadMore: () => Promise<void>;
  /** A failed search, so an empty list isn't read as no one matching. */
  failed: () => boolean;
  retry: () => Promise<void>;
};

/** The first records Quick Access holds that match `search`, by any name, address or company. */
function quickAccessMatches(
  records: MergeCandidate[],
  search: string
): MergeCandidate[] {
  const query = search.trim().toLowerCase();
  const found = (text: string | null | undefined) =>
    !!text && text.toLowerCase().includes(query);
  return records
    .filter(
      (record) =>
        query === '' ||
        found(record.name) ||
        found(record.company) ||
        record.identifiers.some(found)
    )
    .slice(0, 50);
}

type PickRecord = { id: string; teamId?: string | null };

/**
 * The records a merge should offer first, then Quick Access matches, then the
 * server's beyond them while a search is typed, each listed once. A merge
 * stays within one team, so the viewer's other teams' records are left out.
 */
function combinedSource<T extends PickRecord>(options: {
  search: Accessor<string>;
  /** Records of the merge's team to list ahead of the rest while they match. */
  first?: {
    records: () => readonly MergeCandidate[];
    loading: () => boolean;
  };
  team: {
    id: () => string | undefined;
    pending: () => boolean;
    failed: () => boolean;
    retry: () => Promise<void>;
  };
  suggestions: () => readonly T[];
  suggestionsLoading: () => boolean;
  server: {
    results: () => readonly T[];
    isLoading: () => boolean;
    hasMore: () => boolean;
    isLoadingMore: () => boolean;
    loadMore: () => Promise<void>;
    error: () => unknown;
    retry: () => Promise<void>;
  };
  candidate: (record: T) => MergeCandidate;
}): PickSource {
  const searching = () => options.search().trim() !== '';
  const ours = (record: T) =>
    options.team.id() !== undefined && record.teamId === options.team.id();
  return {
    matches: () => {
      const first = quickAccessMatches(
        [...(options.first?.records() ?? [])],
        options.search()
      );
      const seen = new Set(first.map((record) => record.id));
      const local = [
        ...first,
        ...quickAccessMatches(
          options.suggestions().filter(ours).map(options.candidate),
          options.search()
        ).filter((record) => !seen.has(record.id)),
      ];
      if (!searching()) return local;
      for (const record of local) seen.add(record.id);
      return [
        ...local,
        ...options.server
          .results()
          .filter((record) => ours(record) && !seen.has(record.id))
          .map(options.candidate),
      ];
    },
    loading: () =>
      options.team.pending() ||
      options.suggestionsLoading() ||
      (options.first?.loading() ?? false) ||
      (searching() && options.server.isLoading()),
    firstLoading: () => options.first?.loading() ?? false,
    hasMore: () => searching() && options.server.hasMore(),
    loadingMore: () => options.server.isLoadingMore(),
    loadMore: options.server.loadMore,
    // Without the team nothing can be listed, searching or not.
    failed: () =>
      options.team.failed() ||
      (searching() && options.server.error() !== undefined),
    retry: () =>
      options.team.failed() ? options.team.retry() : options.server.retry(),
  };
}

type PickContact = {
  id: string;
  name: string;
  email?: string | null;
  companyName?: string | null;
};

const contactCandidate = (contact: PickContact): MergeCandidate => ({
  id: contact.id,
  name: contact.name,
  identifiers: contact.email ? [contact.email] : [],
  company: contact.companyName ?? null,
});

/**
 * The records a merge can pick from: the current team's, from Quick Access
 * and, while a search is typed, the server's matches beyond it, since a team
 * can hold far more records than Quick Access keeps. Both list one person per
 * primary address, so a merge of people starts with everyone else who holds
 * one of the first person's addresses.
 */
function usePickSource(
  recordType: MergeRecordType,
  search: Accessor<string>,
  start: Accessor<MergeCandidate | undefined>
): PickSource {
  const context = useCrmContext();
  const teamSource = context.createTeamSource();
  const team = {
    // Reading the data of a pending query suspends the dialog; wait it out.
    id: () => (teamSource.isPending ? undefined : teamSource.data?.team.id),
    pending: () => teamSource.isPending,
    failed: () => teamSource.isError,
    retry: async () => {
      await teamSource.refetch();
    },
  };
  return match(recordType)
    .with('company', (): PickSource => {
      const suggestions = context.createCompanySuggestions();
      const server = context.createCompanySearch(search);
      return combinedSource({
        search,
        team,
        suggestions: suggestions.companies,
        suggestionsLoading: () => suggestions.query.isLoading,
        server: { ...server, results: server.companies },
        candidate: (company) => ({
          id: company.id,
          name: company.name,
          identifiers: company.domains.map((domain) => domain.domain),
        }),
      });
    })
    .with('contact', (): PickSource => {
      const suggestions = context.createContactSuggestions();
      const server = context.createContactSearch(search);
      const sharing = context.createContactsSharingAddresses(() => start()?.id);
      return combinedSource({
        search,
        team,
        first: {
          // The address they share is also one to find them by, when it
          // isn't their primary one.
          records: () =>
            sharing.contacts().map((contact) => ({
              ...contactCandidate(contact),
              identifiers: sharedAddressFirst(
                contact.email,
                contact.sharedAddresses
              ),
            })),
          loading: sharing.isLoading,
        },
        suggestions: suggestions.contacts,
        suggestionsLoading: () => suggestions.query.isLoading,
        server: { ...server, results: server.contacts },
        candidate: contactCandidate,
      });
    })
    .exhaustive();
}

/**
 * How long the list waits for the records it lists first before showing the
 * others; whoever they bring later goes below the rows already shown.
 */
const FIRST_RECORDS_WAIT_MS = 1500;

function PickStep(props: {
  recordType: MergeRecordType;
  copy: MergeCopy;
  start: MergeCandidate | undefined;
  picked: MergeCandidate[];
  onToggle: (record: MergeCandidate, on: boolean) => void;
  tooMany: boolean;
  /** Show more and Retry disable or remove themselves while they work. */
  onListSettled: () => void;
}) {
  const [search, setSearch] = createSignal('');
  const settle = (work: Promise<void>) =>
    fireAndForget(work.finally(props.onListSettled), 'crm');
  const source = usePickSource(props.recordType, search, () => props.start);
  // A row never moves once shown, so a click or Enter takes the record the
  // person meant: the list waits a moment for the records it lists first, and
  // a later answer adds rows below. A new search lists afresh.
  const waitedOut = deferredGate(source.firstLoading, FIRST_RECORDS_WAIT_MS);
  const holding = () => source.firstLoading() && !waitedOut();
  const listed = createMemo<{ search: string; rows: MergeCandidate[] }>(
    (previous) => {
      const query = search();
      if (holding()) return { search: query, rows: [] };
      const ranked = source
        .matches()
        .filter((record) => record.id !== props.start?.id);
      return {
        search: query,
        rows: keepListedOrder(
          previous.search === query ? previous.rows : [],
          ranked,
          sameCandidate
        ),
      };
    },
    { search: '', rows: [] }
  );
  const matches = () => listed().rows;
  const picked = (record: MergeCandidate) =>
    props.picked.some((current) => current.id === record.id);
  const toggle = (record: MergeCandidate) =>
    props.onToggle(record, !picked(record));

  // Outside a sheet the search is a combobox over a listbox of the rows, as in
  // the app's entity pickers: arrows move the highlight and Enter ticks it. A
  // sheet's rows stay checkboxes the person taps.
  const asList = () => !isMobile();
  const listId = createUniqueId();
  const optionId = (index: number) => `${listId}-option-${index}`;
  const [active, setActive] = createSignal(0);
  const highlight = createSelectionAnchor({
    items: matches,
    key: (record) => record.id,
    scope: search,
    selectedIndex: active,
    setSelectedIndex: setActive,
  });
  const highlightRow = (index: number) => {
    setActive(index);
    highlight.hold();
  };
  const activeIndex = () => {
    const total = matches().length;
    return total === 0 ? undefined : Math.min(active(), total - 1);
  };
  createEffect(on(search, () => setActive(0), { defer: true }));
  const onSearchKeyDown = (event: KeyboardEvent) => {
    if (
      !asList() ||
      event.defaultPrevented ||
      event.isComposing ||
      event.keyCode === 229
    )
      return;
    const total = matches().length;
    const current = activeIndex();
    if (current === undefined) return;
    const down =
      event.key === 'ArrowDown' || (event.ctrlKey && event.key === 'j');
    const up = event.key === 'ArrowUp' || (event.ctrlKey && event.key === 'k');
    if (down || up) {
      event.preventDefault();
      const next = (current + (down ? 1 : -1) + total) % total;
      highlightRow(next);
      document
        .getElementById(optionId(next))
        ?.scrollIntoView({ block: 'nearest' });
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      const record = matches()[current];
      if (record) toggle(record);
    }
  };
  // Picking a row keeps focus in the search, where the keys work.
  const keepSearchFocus = (event: Event) => event.preventDefault();
  return (
    <>
      <ActionDialogShell.Header>
        <ActionDialogShell.Title>
          {props.copy.pickTitle()}
        </ActionDialogShell.Title>
        <ActionDialogShell.Description>
          {props.copy.pickDescription(props.start?.name ?? '')}
        </ActionDialogShell.Description>
      </ActionDialogShell.Header>
      <Input
        aria-label={props.copy.searchLabel()}
        data-merge-focus="primary"
        placeholder={props.copy.searchPlaceholder()}
        value={search()}
        role={asList() ? 'combobox' : undefined}
        aria-autocomplete={asList() ? 'list' : undefined}
        aria-expanded={asList() ? matches().length > 0 : undefined}
        aria-controls={asList() && matches().length > 0 ? listId : undefined}
        aria-activedescendant={(() => {
          const current = activeIndex();
          return asList() && current !== undefined
            ? optionId(current)
            : undefined;
        })()}
        onInput={(event) => setSearch(event.currentTarget.value)}
        onKeyDown={onSearchKeyDown}
      />
      <Show when={props.tooMany}>
        <p class="text-sm text-failure" role="status">
          {props.copy.tooMany(MAX_MERGE_SOURCES + 1)}
        </p>
      </Show>
      <Show
        when={!holding()}
        fallback={
          // Enough rows to reach the dialog's height cap, as a full list
          // does, so the dialog doesn't grow and move the search when the
          // rows arrive.
          <Skeleton.List
            variant="entity"
            count={15}
            label={t('common.loadingOptions')}
          />
        }
      >
        <Show
          // More pages may hold this team's matches even when this one held
          // only other teams' records: offer them, never "no matches".
          when={
            matches().length > 0 ||
            source.loading() ||
            source.failed() ||
            source.hasMore()
          }
          fallback={
            <p class="text-sm text-ink-muted">{props.copy.noMatches()}</p>
          }
        >
          <Show
            when={asList()}
            fallback={
              <div class="flex flex-col gap-1">
                <For each={matches()}>
                  {(record) => (
                    <Checkbox
                      class="flex min-h-11 items-center gap-3 rounded-lg px-2"
                      checked={picked(record)}
                      onChange={(checked) => props.onToggle(record, checked)}
                    >
                      <Checkbox.Control />
                      <Checkbox.Label class="min-w-0 flex-1">
                        <CandidateLine
                          recordType={props.recordType}
                          candidate={record}
                        />
                      </Checkbox.Label>
                    </Checkbox>
                  )}
                </For>
              </div>
            }
          >
            <div
              id={listId}
              role="listbox"
              aria-label={props.copy.pickTitle()}
              aria-multiselectable="true"
              class="flex flex-col gap-1"
              onPointerDown={keepSearchFocus}
              onMouseDown={keepSearchFocus}
            >
              <For each={matches()}>
                {(record, index) => (
                  <PickOption
                    id={optionId(index())}
                    recordType={props.recordType}
                    candidate={record}
                    picked={picked(record)}
                    highlighted={index() === activeIndex()}
                    onToggle={() => toggle(record)}
                    onPoint={() => highlightRow(index())}
                  />
                )}
              </For>
            </div>
          </Show>
        </Show>
      </Show>
      <Show when={source.failed()}>
        <div
          class="flex items-center gap-2 text-sm text-ink-muted"
          role="alert"
        >
          <span>{props.copy.searchFailed()}</span>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => settle(source.retry())}
          >
            {t('common.retry')}
          </Button>
        </div>
      </Show>
      <Show when={source.hasMore() && !source.failed()}>
        <Button
          variant="ghost"
          size="sm"
          disabled={source.loadingMore()}
          onClick={() => settle(source.loadMore())}
        >
          {t('common.showMore')}
        </Button>
      </Show>
    </>
  );
}

/** A row of the pick list outside a sheet: an option the search highlights. */
function PickOption(props: {
  id: string;
  recordType: MergeRecordType;
  candidate: MergeCandidate;
  picked: boolean;
  highlighted: boolean;
  onToggle: () => void;
  onPoint: () => void;
}) {
  return (
    <div
      id={props.id}
      role="option"
      aria-selected={props.picked}
      class="flex min-h-11 cursor-default items-center gap-3 rounded-lg px-2"
      classList={{ 'bg-hover': props.highlighted }}
      onClick={() => props.onToggle()}
      // A move, not an enter: rows scrolling under a resting pointer keep the
      // highlight where the keys left it.
      onMouseMove={() => props.onPoint()}
    >
      <InlineCheckbox checked={props.picked} size="md" />
      <CandidateLine
        recordType={props.recordType}
        candidate={props.candidate}
      />
    </div>
  );
}

function Section(props: { title: string; children: JSX.Element }) {
  return (
    <section class="space-y-1.5">
      <h3 class="text-xs font-medium text-ink-muted">{props.title}</h3>
      {props.children}
    </section>
  );
}

type ValueLabel = (propertyId: string, value: unknown) => string | undefined;

function ReviewBody(props: {
  copy: MergeCopy;
  review: MergeReview;
  survivor: string;
  sharing: MergeSharingChoice;
  sharingLocked: boolean;
  onSharing: (choice: MergeSharingChoice) => void;
  valueLabel: ValueLabel;
  /** The people merges that run with a company merge. */
  people?: JSX.Element;
}) {
  const leavingName = (person: MergeOtherCompanyPerson) => {
    if (person.label) return person.label;
    const source = props.review.sources.find(
      (source) => source.id === person.contactId
    );
    return source ? mergeName(source) : (person.name ?? '');
  };
  return (
    <div class="space-y-4">
      <ReviewSections
        copy={props.copy}
        review={props.review}
        survivor={props.survivor}
        valueLabel={props.valueLabel}
      />
      <Show when={props.review.leavingPeople?.length}>
        <Section title={t('crm.mergeLeavingCompanies')}>
          <ul class="space-y-1 text-sm text-ink">
            <For each={props.review.leavingPeople}>
              {(person) => (
                <li>
                  {t('crm.mergeLeavesCompany', {
                    name: leavingName(person),
                    company: person.companyName,
                  })}
                </li>
              )}
            </For>
          </ul>
        </Section>
      </Show>
      {props.people}
      <Section title={t('crm.mergeEmailSync')}>
        <ul class="space-y-1 text-sm text-ink">
          <li>
            {props.review.emailSync.survivorSyncs
              ? t('crm.mergeSyncOn', { name: props.survivor })
              : t('crm.mergeSyncOff', { name: props.survivor })}
          </li>
          <Show when={props.review.emailSync.keptOut.length > 0}>
            <li>
              {t('crm.mergeSyncKeptOut', {
                domains: joinNames(props.review.emailSync.keptOut),
              })}
            </li>
          </Show>
        </ul>
      </Section>
      <Show when={props.review.sharingRules}>
        {(rules) => (
          <SharingChoice
            copy={props.copy}
            rules={rules()}
            value={props.sharing}
            locked={props.sharingLocked}
            onChange={props.onSharing}
          />
        )}
      </Show>
      <p class="flex items-center gap-1.5 text-sm text-failure">
        <WarningIcon class="size-4 shrink-0" />
        {t('crm.mergeUndoWarning')}
      </p>
    </div>
  );
}

/**
 * What a merge leaves on the record kept, as a company merge's review and
 * each of its people merges show it.
 */
function ReviewSections(props: {
  copy: MergeCopy;
  review: MergePeopleReview;
  survivor: string;
  valueLabel: ValueLabel;
}) {
  const sourceName = (id: string) => {
    const source = props.review.sources.find((source) => source.id === id);
    return source ? mergeName(source) : '';
  };
  const moves = () => {
    const { moves } = props.review;
    return [
      moves.contacts > 0 && t('crm.mergeMovePeople', { count: moves.contacts }),
      moves.pipelineEntries > 0 &&
        t('crm.mergeMoveEntries', { count: moves.pipelineEntries }),
      moves.references > 0 &&
        t('crm.mergeMoveLinks', { count: moves.references }),
      moves.discussionMessages > 0 &&
        t('crm.mergeMoveMessages', { count: moves.discussionMessages }),
    ].filter((line): line is string => typeof line === 'string');
  };
  const label = (propertyId: string, value: unknown) =>
    props.valueLabel(propertyId, value) ?? t('crm.mergeConflictValue');
  return (
    <>
      <Section title={props.copy.identifiers()}>
        <div class="flex flex-wrap gap-1.5">
          <For each={props.review.identifiers}>
            {(identifier, index) => (
              <Badge variant="secondary" size="sm">
                <props.copy.IdentifierIcon class="size-3" />
                {identifier}
                <Show when={index() === 0}>
                  <span class="font-normal text-ink-muted">
                    {t('crm.mergePrimary')}
                  </span>
                </Show>
              </Badge>
            )}
          </For>
        </div>
      </Section>
      <Section title={t('crm.mergeMovesTo', { name: props.survivor })}>
        <Show
          when={moves().length > 0}
          fallback={
            <p class="text-sm text-ink-muted">{props.copy.movesNothing()}</p>
          }
        >
          <ul class="grid grid-cols-2 gap-x-4 gap-y-1 text-sm text-ink touch:grid-cols-1">
            <For each={moves()}>{(line) => <li>{line}</li>}</For>
          </ul>
        </Show>
      </Section>
      <Show when={props.review.sharedPipelines.length > 0}>
        <Section title={t('crm.mergePipelines')}>
          <ul class="space-y-1 text-sm text-ink">
            <For each={props.review.sharedPipelines}>
              {(pipeline) => (
                <li>
                  {t('crm.mergeSharedPipeline', {
                    pipeline: pipeline.name,
                    count: pipeline.entriesAfter,
                  })}
                </li>
              )}
            </For>
          </ul>
        </Section>
      </Show>
      <Show
        when={
          props.review.conflicts.length > 0 ||
          props.review.linkedinConflict ||
          props.review.roleConflict
        }
      >
        <Section title={t('crm.mergeConflicts')}>
          <div
            class="max-h-64 divide-y divide-edge-divider overflow-y-auto rounded-lg border border-edge-divider text-sm"
            data-merge-conflicts
          >
            <div class="grid grid-cols-[6rem_1fr_1fr] gap-3 px-3 py-1.5 text-xs text-ink-muted">
              <span />
              <span>{t('crm.mergeConflictKept')}</span>
              <span>{t('crm.mergeConflictDropped')}</span>
            </div>
            <For each={props.review.conflicts}>
              {(conflict) => (
                <div class="grid grid-cols-[6rem_1fr_1fr] gap-3 px-3 py-2">
                  <span class="min-w-0 truncate text-ink-muted">
                    {conflict.propertyName}
                  </span>
                  <span class="min-w-0 wrap-break-word text-ink">
                    {label(conflict.propertyId, conflict.kept)}
                  </span>
                  <span class="min-w-0 text-ink-muted">
                    <For each={conflict.dropped}>
                      {(dropped) => (
                        <span class="block wrap-break-word">
                          <s>{label(conflict.propertyId, dropped.value)}</s>{' '}
                          <span class="text-xs text-ink-extra-muted touch:block">
                            {sourceName(dropped.recordId)}
                          </span>
                        </span>
                      )}
                    </For>
                  </span>
                </div>
              )}
            </For>
            <Show when={props.review.linkedinConflict}>
              {(conflict) => (
                <div class="grid grid-cols-[6rem_1fr_1fr] gap-3 px-3 py-2">
                  <span class="min-w-0 truncate text-ink-muted">
                    {t('crm.linkedin')}
                  </span>
                  <span class="min-w-0 wrap-break-word text-ink">
                    {linkedinLinkLabel(conflict().kept)}
                  </span>
                  <span class="min-w-0 text-ink-muted">
                    <For each={conflict().dropped}>
                      {(dropped) => (
                        <span class="block wrap-break-word">
                          <s>{linkedinLinkLabel(dropped.url)}</s>{' '}
                          <span class="text-xs text-ink-extra-muted touch:block">
                            {sourceName(dropped.recordId)}
                          </span>
                        </span>
                      )}
                    </For>
                  </span>
                </div>
              )}
            </Show>
            <Show when={props.review.roleConflict}>
              {(conflict) => (
                <div class="grid grid-cols-[6rem_1fr_1fr] gap-3 px-3 py-2">
                  <span class="min-w-0 truncate text-ink-muted">
                    {t('crm.role')}
                  </span>
                  <span class="min-w-0 wrap-break-word text-ink">
                    {conflict().kept}
                  </span>
                  <span class="min-w-0 text-ink-muted">
                    <For each={conflict().dropped}>
                      {(dropped) => (
                        <span class="block wrap-break-word">
                          <s>{dropped.role}</s>{' '}
                          <span class="text-xs text-ink-extra-muted touch:block">
                            {sourceName(dropped.recordId)}
                          </span>
                        </span>
                      )}
                    </For>
                  </span>
                </div>
              )}
            </Show>
          </div>
        </Section>
      </Show>
    </>
  );
}

/** Keep or stop teammates' email sharing that names a merged record. */
function SharingChoice(props: {
  copy: MergeCopy;
  rules: { teammates: number; keepFits: boolean };
  value: MergeSharingChoice;
  locked: boolean;
  onChange: (choice: MergeSharingChoice) => void;
}) {
  return (
    <Section title={t('crm.mergeSharing')}>
      <p class="text-sm text-ink">
        {props.copy.sharingDescription(props.rules.teammates)}
      </p>
      <RadioGroup
        size="md"
        aria-label={t('crm.mergeSharingLabel')}
        class="grid gap-1.5"
        value={props.value}
        disabled={props.locked}
        onChange={(value) => props.onChange(value as MergeSharingChoice)}
      >
        <RadioGroup.Item value="keep" disabled={!props.rules.keepFits}>
          <RadioGroup.ItemControl />
          <RadioGroup.ItemLabel>
            {t('crm.mergeSharingKeep')}
          </RadioGroup.ItemLabel>
        </RadioGroup.Item>
        <Show when={!props.rules.keepFits}>
          <p class="pl-6 text-xs text-ink-muted">
            {t('crm.mergeSharingTooLarge')}
          </p>
        </Show>
        <RadioGroup.Item value="stop">
          <RadioGroup.ItemControl />
          <RadioGroup.ItemLabel>
            {t('crm.mergeSharingStop')}
          </RadioGroup.ItemLabel>
        </RadioGroup.Item>
      </RadioGroup>
    </Section>
  );
}

const sameKeys = (a: string[], b: string[]) =>
  a.length === b.length && a.every((key, index) => key === b[index]);

/**
 * The people a company merge makes one person each: whom each group keeps,
 * and what that people merge does. Groups and people stay mounted while a
 * new choice is reviewed, so the radio that changed keeps focus.
 */
function PeopleGroups(props: {
  groups: MergePeopleGroup[];
  keep: (group: MergePeopleGroup) => string;
  companyName: (id: string) => string;
  sharing: (group: MergePeopleGroup) => MergeSharingChoice;
  locked: boolean;
  busy: boolean;
  onKeep: (group: MergePeopleGroup, contactId: string) => void;
  onSharing: (group: MergePeopleGroup, choice: MergeSharingChoice) => void;
  valueLabel: ValueLabel;
}) {
  const keys = createMemo(() => props.groups.map(peopleGroupKey), [], {
    equals: sameKeys,
  });
  const groupOf = (key: string) =>
    props.groups.find((group) => peopleGroupKey(group) === key);
  return (
    <Section title={t('crm.mergePeopleGroupsTitle')}>
      <p class="text-sm text-ink-muted">{t('crm.mergePeopleGroupsBody')}</p>
      <div class="space-y-3" aria-busy={props.busy}>
        <For each={keys()}>
          {(key) => (
            <Show when={groupOf(key)}>
              {(group) => (
                <PeopleGroup
                  group={group()}
                  keep={props.keep(group())}
                  companyName={props.companyName}
                  sharing={props.sharing(group())}
                  locked={props.locked}
                  busy={props.busy}
                  onKeep={(contactId) => props.onKeep(group(), contactId)}
                  onSharing={(choice) => props.onSharing(group(), choice)}
                  valueLabel={props.valueLabel}
                />
              )}
            </Show>
          )}
        </For>
      </div>
    </Section>
  );
}

function PeopleGroup(props: {
  group: MergePeopleGroup;
  keep: string;
  companyName: (id: string) => string;
  sharing: MergeSharingChoice;
  locked: boolean;
  busy: boolean;
  onKeep: (contactId: string) => void;
  onSharing: (choice: MergeSharingChoice) => void;
  valueLabel: ValueLabel;
}) {
  const ids = createMemo(
    () => props.group.people.map((person) => person.contactId),
    [],
    { equals: sameKeys }
  );
  const person = (id: string) =>
    props.group.people.find((candidate) => candidate.contactId === id);
  const addresses = () => joinNames(props.group.addresses);
  return (
    <Card variant="filled" depth={3} data-merge-people-group>
      <Card.Body class="space-y-3">
        <p class="text-sm font-medium break-all text-ink">{addresses()}</p>
        <RadioGroup
          size="md"
          aria-label={t('crm.mergePeopleGroupKeepLabel', {
            address: addresses(),
          })}
          class="grid gap-1.5"
          value={props.keep}
          disabled={props.locked}
          onChange={props.onKeep}
        >
          <For each={ids()}>
            {(id) => (
              <RadioGroup.Item value={id}>
                <RadioGroup.ItemControl />
                <RadioGroup.ItemLabel class="min-w-0 break-words">
                  {t('crm.mergePeopleGroupPerson', {
                    name: person(id)?.name || person(id)?.addresses[0] || '',
                    company: props.companyName(person(id)?.companyId ?? ''),
                  })}
                  <Show when={person(id)?.archived}>
                    {' '}
                    <Badge variant="secondary" size="sm">
                      {t('crm.mergeArchived')}
                    </Badge>
                  </Show>
                </RadioGroup.ItemLabel>
              </RadioGroup.Item>
            )}
          </For>
        </RadioGroup>
        <Show when={props.group.review}>
          {(review) => (
            <div class="space-y-3" classList={{ 'opacity-60': props.busy }}>
              <ReviewSections
                copy={COPY.contact}
                review={review()}
                survivor={mergeName(review().survivor)}
                valueLabel={props.valueLabel}
              />
              <Show when={review().sharingRules}>
                {(rules) => (
                  <SharingChoice
                    copy={COPY.contact}
                    rules={rules()}
                    value={props.sharing}
                    locked={props.locked}
                    onChange={props.onSharing}
                  />
                )}
              </Show>
            </div>
          )}
        </Show>
      </Card.Body>
    </Card>
  );
}

type ArchivedPerson = { contactId: string; name: string };

type RestorePeople = {
  restoring: boolean;
  busy: boolean;
  run: (people: ArchivedPerson[], button: HTMLElement) => void;
};

function Blocked(props: {
  block: MergeBlock;
  copy: MergeCopy;
  records: MergeCandidate[];
  peopleMerges?: MergePeopleMerges | null;
  restore?: RestorePeople;
}) {
  const nameOf = (id: string) =>
    props.records.find((record) => record.id === id)?.name ?? '';
  const sameAddress = () =>
    props.block.kind === 'same_address_people' ? props.block.people : undefined;
  const otherCompanies = () =>
    props.block.kind === 'different_companies' ? props.block.people : undefined;
  return (
    <Switch
      fallback={
        <Refusal title={props.copy.blockedTitle()}>
          <p>{t('crm.mergeNothingChanged')}</p>
        </Refusal>
      }
    >
      <Match when={sameAddress()}>
        {(people) => (
          <SameAddress
            people={people()}
            company={nameOf}
            peopleMerges={props.peopleMerges}
            restore={props.restore}
          />
        )}
      </Match>
      <Match when={otherCompanies()}>
        {(people) => <OtherCompanies people={people()} name={nameOf} />}
      </Match>
    </Switch>
  );
}

type PeopleMergeReason = {
  text: string;
  archived?: { people: ArchivedPerson[]; names: string };
};

/** Why the people merges that would resolve a same-address block can't run. */
function peopleMergeReasons(merges: MergePeopleMerges): PeopleMergeReason[] {
  if (merges.tooManyGroups != null)
    return [
      {
        text: t('crm.mergePeopleTooManyGroups', {
          count: merges.tooManyGroups,
          max: merges.maxGroups,
        }),
      },
    ];
  return merges.groups.flatMap((group): PeopleMergeReason[] => {
    const people = (ids: string[]) =>
      group.people
        .filter((person) => ids.includes(person.contactId))
        .map((person) => ({
          contactId: person.contactId,
          name: person.name || person.addresses[0] || '',
        }));
    return match(group.blocked ?? null)
      .with(null, () => [])
      .with({ kind: 'archived_people' }, (block) => {
        const archived = people(block.contactIds);
        const names = joinNames(archived.map((person) => person.name));
        return [
          {
            text: t('crm.mergePeopleGroupArchived', { names }),
            archived: { people: archived, names },
          },
        ];
      })
      .with({ kind: 'too_many_people' }, (block) => [
        {
          text: t('crm.mergePeopleGroupTooMany', {
            count: block.people,
            max: block.max,
            address: joinNames(group.addresses),
          }),
        },
      ])
      .with({ kind: 'unknown' }, () => [{ text: t('crm.mergeBlockedTitle') }])
      .exhaustive();
  });
}

function SameAddress(props: {
  people: MergeSameAddressPerson[];
  company: (id: string) => string;
  /** From a server that merges people with their companies. */
  peopleMerges?: MergePeopleMerges | null;
  restore?: RestorePeople;
}) {
  return (
    <Refusal title={t('crm.mergeSameAddressTitle')}>
      <Show
        when={props.peopleMerges}
        fallback={<p>{t('crm.mergeSameAddressBody')}</p>}
      >
        {(merges) => (
          <>
            <p>{t('crm.mergeSameAddressPeopleBlocked')}</p>
            <ul class="space-y-2">
              <For each={peopleMergeReasons(merges())}>
                {(reason) => (
                  <li class="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <span class="min-w-0">{reason.text}</span>
                    <Show
                      when={
                        props.restore && reason.archived
                          ? { restore: props.restore, people: reason.archived }
                          : undefined
                      }
                    >
                      {(action) => (
                        <Button
                          variant="secondary"
                          size="sm"
                          disabled={action().restore.busy}
                          data-merge-restore={action()
                            .people.people.map((person) => person.contactId)
                            .join(' ')}
                          aria-label={t('crm.mergeRestorePeopleLabel', {
                            names: action().people.names,
                          })}
                          onClick={(event) =>
                            action().restore.run(
                              action().people.people,
                              event.currentTarget
                            )
                          }
                        >
                          <Show when={action().restore.restoring}>
                            <Spinner size="sm" decorative />
                          </Show>
                          {t('crm.mergeRestorePeople')}
                        </Button>
                      )}
                    </Show>
                  </li>
                )}
              </For>
            </ul>
          </>
        )}
      </Show>
      <ul class="space-y-1">
        <For each={props.people}>
          {(person) => (
            <li>
              {t('crm.mergeSameAddressPerson', {
                name: person.name || person.address,
                address: person.address,
                company: props.company(person.recordId),
              })}
              <Show when={person.archived}>
                {' '}
                <Badge variant="secondary" size="sm">
                  {t('crm.mergeArchived')}
                </Badge>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <p>{t('crm.mergeNothingChanged')}</p>
    </Refusal>
  );
}

function OtherCompanies(props: {
  people: MergeOtherCompanyPerson[];
  name: (id: string) => string;
}) {
  return (
    <Refusal title={t('crm.mergeDifferentCompaniesTitle')}>
      <p>{t('crm.mergeDifferentCompaniesBody')}</p>
      <ul class="space-y-1">
        <For each={props.people}>
          {(person) => (
            <li>
              {t('crm.mergeDifferentCompaniesPerson', {
                name: person.name || props.name(person.contactId),
                company: person.companyName,
              })}
            </li>
          )}
        </For>
      </ul>
      <p>{t('crm.mergeNothingChanged')}</p>
    </Refusal>
  );
}

function Refusal(props: { title: string; children: JSX.Element }) {
  return (
    <div
      role="alert"
      class="flex gap-3 rounded-lg border border-edge-divider p-3"
    >
      <WarningIcon class="mt-0.5 size-4 shrink-0 text-failure" />
      <div class="min-w-0 space-y-2 text-sm text-ink-muted">
        <p class="font-medium text-ink">{props.title}</p>
        {props.children}
      </div>
    </div>
  );
}
