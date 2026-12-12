import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { formatLocale, t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { enableCrmSelectiveEmailContribution } from '@core/constant/featureFlags';
import { isMobile } from '@core/mobile/isMobile';
import { debouncedDependent } from '@core/util/debounce';
import {
  MAX_ADDRESS_LENGTH,
  parseEmailTarget,
  splitEmailTargets,
} from '@core/util/domain';
import { fireAndForget } from '@core/util/fireAndForget';
import BuildingIcon from '@icon/system/regular/building.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { until } from '@solid-primitives/promise';
import {
  Badge,
  Button,
  Checkbox,
  Dialog,
  Hotkey,
  Input,
  Panel,
  RadioGroup,
} from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createMemo,
  createSignal,
  For,
  Match,
  onMount,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { match } from 'ts-pattern';
import { DialogEscape } from '../components/dialog-escape';
import { useCrmContext } from '../context/crm-context';
import type { EmailPolicySource } from '../context/email-policy';
import { rulesKeepSharingOff } from '../core/email-privacy';
import {
  atOrUnder,
  colleagueDomain,
  companyCheck,
  coveringDomain,
  domainOf,
  groupCheck,
  hasShareTargets,
  initialShareSelection,
  isColleagueAddress,
  keepCompanyIdentity,
  matchesShareSearch,
  ruleRefused,
  type SavedShareRules,
  SHARE_GROUPS,
  type ShareCompany,
  type ShareGroup,
  type ShareSelection,
  sameShareRules,
  savedShareRules,
  shareCompanies,
  shareCounts,
  shareRules,
  stopsSharing,
  withCompanies,
  withPeople,
  withShareTargets,
} from '../core/email-share-picker';
import {
  createEmailPolicySettings,
  type EmailPolicySettings,
} from '../primitives/email-policy-settings';

const FIRST_ROWS = 30;
const MORE_ROWS = 20;

type PrivacySource = ReturnType<
  ReturnType<typeof useCrmContext>['createEmailPrivacy']
>;

type Target =
  | { kind: 'domain'; domain: string; text: string }
  | {
      kind: 'address';
      address: string;
      text: string;
    };

function groupLabel(group: ShareGroup) {
  return match(group)
    .with('added', () => t('crm.shareGroupAdded'))
    .with('two_way', () => t('crm.shareGroupTwoWay'))
    .with('they_wrote', () => t('crm.shareGroupTheyWrote'))
    .with('you_wrote', () => t('crm.shareGroupYouWrote'))
    .with('automated', () => t('crm.shareGroupAutomated'))
    .exhaustive();
}

function shareDate(value: string | undefined) {
  if (!value) return '';
  const date = new Date(value);
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
    year:
      date.getFullYear() === new Date().getFullYear() ? undefined : 'numeric',
  }).format(date);
}

function peopleSummary(company: ShareCompany) {
  const names = company.people
    .slice(0, 2)
    .map((person) => person.name ?? person.email);
  const more = company.totalPeople - names.length;
  if (names.length === 0) return '';
  const shown =
    names.length === 1
      ? names[0]
      : t('crm.shareTwoNames', { first: names[0], second: names[1] });
  return more > 0
    ? t('crm.shareNamesAndMore', { names: shown, count: more })
    : shown;
}

function selectedItems(selection: ShareSelection) {
  const counts = shareCounts(selection);
  const companies = t('crm.shareCompanies', { count: counts.companies });
  const people = t('crm.sharePeople', { count: counts.people });
  if (counts.companies && counts.people)
    return t('crm.shareBoth', { companies, people });
  if (counts.companies) return companies;
  if (counts.people) return people;
  return undefined;
}

/**
 * Turning on email sharing, or changing it: share all mail, or choose the
 * companies and people from recent mail whose threads are shared and who
 * become CRM records. `start: 'pick'` opens straight on the list, to edit
 * what a selected mailbox shares.
 */
export function EmailShareDialog(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
  start: 'choice' | 'pick';
  /** The mailbox to share; the primary when absent. */
  linkId?: string;
  /** The flow saved a change; the dialog closes either way. */
  onDone?: () => void;
  /** Called before Review opens the blocked domains, so a host dialog can step aside. */
  onReview?: () => void;
}) {
  return (
    <DialogEscape open={props.open} onEscape={() => props.onOpenChange(false)}>
      {(dialog) => (
        <Dialog
          open={props.open}
          contentRef={dialog.contentRef}
          onOpenChange={props.onOpenChange}
          onCloseAutoFocus={dialog.restoreFocus}
          position="center"
          visibleScrim
          class={isMobile() ? undefined : 'w-[min(640px,calc(100vw-2rem))]'}
        >
          <Show when={props.open}>
            <EmailShareFlow
              start={props.start}
              linkId={props.linkId}
              onCancel={() => props.onOpenChange(false)}
              onDone={() => {
                props.onOpenChange(false);
                props.onDone?.();
              }}
              onReview={() => {
                dialog.handOffFocus();
                props.onOpenChange(false);
                props.onReview?.();
              }}
            />
          </Show>
        </Dialog>
      )}
    </DialogEscape>
  );
}

function EmailShareFlow(props: {
  start: 'choice' | 'pick';
  linkId?: string;
  /** Leaves the flow without a change. */
  onCancel(): void;
  /** The flow saved a change. */
  onDone(): void;
  /** Leaves the flow for the blocked domains. */
  onReview(): void;
}) {
  const context = useCrmContext();
  const flag = useFeatureFlag(enableCrmSelectiveEmailContribution);
  const policySource = context.createEmailPolicy(() => props.linkId);
  const privacy = context.createEmailPrivacy();
  const settings = createEmailPolicySettings(
    policySource,
    () => !!flag().enabled
  );
  usePending('crm.email_policy.load', () => policySource.query.isLoading);
  const [step, setStep] = createSignal(untrack(() => props.start));
  let choices: HTMLDivElement | undefined;
  const focusChoice = () =>
    choices
      ?.querySelector<HTMLInputElement>('input[type="radio"]:checked')
      ?.focus();
  // Back replaces the picker, and the Back button that had focus with it; the
  // chosen option takes focus instead of the page behind the dialog. Phones
  // leave focus alone, as the picker's field does.
  const backToChoice = () => {
    setStep('choice');
    if (isMobile()) return;
    queueMicrotask(() => {
      const active = document.activeElement;
      if (active && active !== document.body) return;
      focusChoice();
    });
  };
  // The options wait for the policy, so the default never flips under the
  // person. When they arrive after the dialog opened, the dialog's autofocus
  // has already gone to Cancel; the chosen option takes it, unless focus has
  // left the dialog.
  let focusOnArrival = untrack(() => !settings.policy());
  const bindChoices = (element: HTMLDivElement) => {
    choices = element;
    if (!focusOnArrival) return;
    focusOnArrival = false;
    if (isMobile()) return;
    queueMicrotask(() => {
      const active = document.activeElement;
      const dialog = element.closest('[role="dialog"]');
      if (active && active !== document.body && !dialog?.contains(active))
        return;
      focusChoice();
    });
  };
  const [picked, setPicked] = createSignal<'all' | 'choose'>();
  // With sharing off but rules saved, the member already picked what to share,
  // so the default starts there rather than on all mail.
  const choice = () => {
    const chosen = picked();
    if (chosen) return chosen;
    const mode = settings.mode();
    if (mode === 'selected') return 'choose';
    if (mode !== 'off') return 'all';
    return hasShareTargets(savedShareRules(settings.policy()?.rules))
      ? 'choose'
      : 'all';
  };
  const busy = () => settings.state.busy || privacy.update.isPending;
  // A conflict ends the edit: reread the policy and start the step again.
  const [round, setRound] = createSignal(0);
  const reload = async () => {
    await policySource.query.refetch();
    settings.discardEdit();
    setRound((count) => count + 1);
  };

  // Saved rules outlive a stop, and the legacy consent switch refuses to turn
  // them into all mail; only the policy's own command can.
  const rulesKept = () => settings.policy()?.mode === 'selected';
  const rulesKeepOff = () => {
    const policy = settings.policy();
    return !!policy && rulesKeepSharingOff(policy, settings.canAuthor());
  };
  const shareAll = async () => {
    const mode = settings.mode();
    if (mode === 'all' || busy()) return;
    if (mode === 'off' && !rulesKept()) {
      privacy.update.mutate(
        {
          action: 'set_consent',
          enabled: true,
          link_id: settings.policy()?.link_id ?? props.linkId,
        },
        { onSuccess: props.onDone }
      );
      return;
    }
    settings.beginEdit();
    if (await settings.changeMode('enable_all')) props.onDone();
  };

  const reviewBlocked = () => {
    props.onReview();
    context.openBlockedDomains();
  };

  return (
    <Panel
      depth={2}
      class={isMobile() ? undefined : 'max-h-[85dvh] rounded-xl text-ink'}
    >
      <Switch>
        <Match when={policySource.query.isError && !settings.policy()}>
          <Panel.Header class="px-5">
            <Dialog.Title class="font-semibold">
              {t('crm.shareTitle')}
            </Dialog.Title>
          </Panel.Header>
          <Panel.Body class="p-5">
            <p role="alert" class="text-sm text-failure">
              {t('crm.privacyLoadFailed')}
            </p>
          </Panel.Body>
          <Dialog.Footer class="justify-end gap-2 px-5 py-3">
            <Button variant="ghost" onClick={props.onCancel}>
              {t('common.cancel')}
            </Button>
            <Button
              variant="primary"
              onClick={() => fireAndForget(policySource.query.refetch(), 'crm')}
            >
              {t('crm.privacyRetry')}
            </Button>
          </Dialog.Footer>
        </Match>
        <Match when={step() === 'choice'}>
          <Panel.Header class="px-5">
            <Dialog.Title class="font-semibold">
              {t('crm.shareTitle')}
            </Dialog.Title>
          </Panel.Header>
          <Panel.Body scroll={!isMobile()} class="space-y-4 p-5">
            <Show
              when={settings.policy()}
              fallback={
                <Skeleton.Root
                  label={t('crm.privacyLoading')}
                  class="grid grid-cols-1 gap-2"
                >
                  <Skeleton.Box radius="xl" class="h-24 w-full" />
                  <Skeleton.Box radius="xl" class="h-24 w-full" />
                </Skeleton.Root>
              }
            >
              <RadioGroup
                ref={bindChoices}
                variant="cards"
                size="md"
                aria-label={t('crm.shareTitle')}
                class="grid grid-cols-1 gap-2"
                value={choice()}
                onChange={(value) =>
                  setPicked(value === 'choose' ? 'choose' : 'all')
                }
              >
                <RadioGroup.Item value="all">
                  <RadioGroup.ItemControl class="mt-0.5" />
                  <RadioGroup.ItemLabel class="min-w-0 flex-1 space-y-1">
                    <span class="flex items-center gap-2 font-medium">
                      {t('crm.shareAll')}
                      <Show when={settings.mode() === 'all'}>
                        <Badge variant="outline" size="sm">
                          {t('crm.policyModeCurrent')}
                        </Badge>
                      </Show>
                    </span>
                    <span class="block text-sm text-ink-muted">
                      {t('crm.shareAllDescription')}
                    </span>
                  </RadioGroup.ItemLabel>
                </RadioGroup.Item>
                <RadioGroup.Item
                  value="choose"
                  disabled={!settings.canAuthor()}
                >
                  <RadioGroup.ItemControl class="mt-0.5" />
                  <RadioGroup.ItemLabel class="min-w-0 flex-1 space-y-1">
                    <span class="flex items-center gap-2 font-medium">
                      {t('crm.shareChoose')}
                      <Show when={settings.mode() === 'selected'}>
                        <Badge variant="outline" size="sm">
                          {t('crm.policyModeCurrent')}
                        </Badge>
                      </Show>
                    </span>
                    <span class="block text-sm text-ink-muted">
                      {t('crm.shareChooseDescription')}
                    </span>
                  </RadioGroup.ItemLabel>
                </RadioGroup.Item>
              </RadioGroup>
            </Show>
            <Show when={rulesKeepOff()}>
              <p class="text-sm text-ink-muted">{t('crm.shareRulesKept')}</p>
            </Show>
            <p class="text-sm text-ink-muted">
              {t('crm.shareAlwaysOut')}{' '}
              <Button variant="link" size="sm" onClick={reviewBlocked}>
                {t('crm.shareReviewBlocked')}
              </Button>
            </p>
            <PolicyProblem
              settings={settings}
              onReload={() => fireAndForget(reload(), 'crm')}
            />
          </Panel.Body>
          <Dialog.Footer class="justify-end gap-2 px-5 py-3">
            <Button variant="ghost" onClick={props.onCancel}>
              {t('common.cancel')}
            </Button>
            <Show
              when={choice() === 'choose'}
              fallback={
                <Button
                  variant="primary"
                  disabled={
                    !settings.policy() ||
                    settings.mode() === 'all' ||
                    (rulesKept() && !settings.canAuthor()) ||
                    busy()
                  }
                  onClick={() => fireAndForget(shareAll(), 'crm')}
                >
                  {t('crm.shareAll')}
                </Button>
              }
            >
              <Button
                variant="primary"
                disabled={!settings.policy() || !settings.canAuthor()}
                onClick={() => setStep('pick')}
              >
                {t('crm.shareNext')}
              </Button>
            </Show>
          </Dialog.Footer>
        </Match>
        <Match when={step() === 'pick' && settings.policy()}>
          <Show when={round() + 1} keyed>
            <SharePicker
              settings={settings}
              policySource={policySource}
              privacy={privacy}
              backLabel={props.start === 'pick' ? 'cancel' : 'back'}
              onBack={() => {
                if (props.start === 'pick') return props.onCancel();
                settings.discardEdit();
                backToChoice();
              }}
              onReload={() => fireAndForget(reload(), 'crm')}
              onDone={props.onDone}
            />
          </Show>
        </Match>
        <Match when={step() === 'pick'}>
          <Panel.Body class="p-5">
            <Skeleton.Root label={t('crm.privacyLoading')}>
              <Skeleton.Box radius="xl" class="h-24 w-full" />
            </Skeleton.Root>
          </Panel.Body>
        </Match>
      </Switch>
    </Panel>
  );
}

function SharePicker(props: {
  settings: EmailPolicySettings;
  policySource: EmailPolicySource;
  privacy: PrivacySource;
  backLabel: 'back' | 'cancel';
  onBack(): void;
  onReload(): void;
  onDone(): void;
}) {
  const context = useCrmContext();
  props.settings.beginEdit();
  // The saved rules the picker opens on, also while sharing is off or shares
  // all mail, so an edit never starts from nothing and drops them on Save.
  const saved = untrack((): SavedShareRules | undefined => {
    const rules = savedShareRules(props.settings.policy()?.rules);
    return props.settings.mode() === 'selected' || hasShareTargets(rules)
      ? rules
      : undefined;
  });
  // The rules shared now: what Save compares against, and what an unticked
  // row says it stops sharing.
  const shared = untrack(() =>
    props.settings.mode() === 'selected' ? saved : undefined
  );
  // Rule kinds the picker doesn't show stay as the policy has them, in any mode.
  const kept = untrack(
    () => savedShareRules(props.settings.policy()?.rules).kept
  );
  const mailboxEmail = untrack(() =>
    props.settings.policy()?.mailbox_email?.toLowerCase()
  );
  const read = props.policySource.createCorrespondents(() => true);
  usePending('crm.email_policy.correspondents.load', () => read.isLoading);
  const listed = createMemo(() =>
    shareCompanies(read.isSuccess ? read.data : undefined)
  );
  const [store, setStore] = createStore<{
    selection: ShareSelection;
    touched: boolean;
    added: { domains: string[]; addresses: string[] };
    text: string;
    error?: string;
    /** Why a row can't be ticked; unlike the field's error, Save stays on. */
    notice?: string;
    /** A half-typed address is marked once the person leaves the field. */
    marked: boolean;
    checking: boolean;
    open: string[];
    folded: ShareGroup[];
    limit: number;
  }>({
    selection: { domains: [], addresses: [] },
    touched: false,
    added: { domains: [], addresses: [] },
    text: '',
    marked: false,
    checking: false,
    open: [],
    folded: ['automated'],
    limit: FIRST_ROWS,
  });
  // A first share ticks two-way companies as the read arrives, until the
  // person changes something. A rule naming colleagues starts unticked, so
  // saving removes it: the server refuses it.
  const selection = () => {
    if (store.touched) return store.selection;
    const initial = initialShareSelection(listed(), saved);
    return {
      domains: initial.domains.filter(
        (domain) => !colleagueRefusal({ kind: 'domain', domain, text: domain })
      ),
      addresses: initial.addresses.filter(
        (address) =>
          !colleagueRefusal({ kind: 'address', address, text: address })
      ),
    };
  };
  // Picking a row is not leaving a half-typed address unfinished.
  const choose = (change: (current: ShareSelection) => ShareSelection) =>
    setStore({
      selection: change(selection()),
      touched: true,
      marked: false,
      notice: undefined,
    });
  const rows = createMemo<ShareCompany[]>((previous) =>
    keepCompanyIdentity(
      previous,
      withShareTargets(
        listed(),
        [...(saved?.domains ?? []), ...store.added.domains],
        [...(saved?.addresses ?? []), ...store.added.addresses]
      )
    )
  );
  const isRow = (domain: string) =>
    rows().some((company) => company.domain === domain);
  const isListedPerson = (email: string) =>
    rows().some((company) =>
      company.people.some((person) => person.email === email)
    );
  const ordered = createMemo(() =>
    SHARE_GROUPS.flatMap((group) =>
      rows().filter((company) => company.group === group)
    )
  );
  const shown = createMemo(() => new Set(ordered().slice(0, store.limit)));

  const ownDomain = mailboxEmail ? domainOf(mailboxEmail) : undefined;
  const privacySettings = () =>
    props.privacy.query.isSuccess ? props.privacy.query.data : undefined;
  const blocked = (domain: string) => {
    const team = privacySettings()?.teamDomains.find((blocked) =>
      atOrUnder(domain, blocked)
    );
    if (team) return t('crm.shareTeamBlocked', { domain: team });
    const personal = privacySettings()?.personalDomains.find((blocked) =>
      atOrUnder(domain, blocked)
    );
    if (personal) return t('crm.sharePersonalBlocked', { domain: personal });
    return undefined;
  };
  // The read names the mailbox's and the team's domains, personal providers
  // aside. Before it loads, or from a service older than the field, only a
  // whole domain at, under or above the mailbox's own is refused, since an
  // address there can name a person on a shared provider.
  const colleagueRefusal = (target: Target) => {
    const domain =
      target.kind === 'domain' ? target.domain : domainOf(target.address);
    const loaded = read.isSuccess ? read.data : undefined;
    const colleagues = loaded?.internal_domains
      ? colleagueDomain(
          target.kind === 'domain' ? target.domain : target.address,
          loaded
        )
      : target.kind === 'domain' &&
          ownDomain &&
          (atOrUnder(domain, ownDomain) || atOrUnder(ownDomain, domain))
        ? ownDomain
        : undefined;
    if (!colleagues) return undefined;
    return colleagues === ownDomain
      ? t('crm.shareOwnDomain', { domain: colleagues })
      : t('crm.shareTeammateDomain', { domain: colleagues });
  };
  const refusal = (target: Target) => {
    if (target.kind === 'address' && target.address === mailboxEmail)
      return t('crm.shareOwnAddress');
    return (
      colleagueRefusal(target) ??
      blocked(
        target.kind === 'domain' ? target.domain : domainOf(target.address)
      )
    );
  };

  const query = () => store.text.trim();
  const entry = createMemo(() => parseEmailTarget(store.text));
  const found = props.policySource.createCorrespondentSearch(query);
  const matches = createMemo(() => {
    const needle = match(entry())
      .with({ kind: 'domain' }, ({ domain }) => domain)
      .with({ kind: 'address' }, ({ address }) => address)
      .otherwise(() => query());
    return ordered().filter((company) => matchesShareSearch(company, needle));
  });
  // People the read lists show under In your list; anyone else the mail
  // search finds shows here, also at a listed company and once ticked, except
  // colleagues and blocked domains, which the read leaves out too. It waits
  // for the read, which names the colleagues' domains.
  const more = createMemo(() => {
    if (read.isLoading) return [];
    const known = new Set(
      listed().flatMap((company) =>
        company.people.map((person) => person.email)
      )
    );
    const byDomain = new Map<string, ShareCompany>();
    for (const suggestion of found()) {
      const email = suggestion.email.toLowerCase();
      const domain = domainOf(email);
      if (
        known.has(email) ||
        email === mailboxEmail ||
        isColleagueAddress(email, read.data) ||
        blocked(domain)
      )
        continue;
      const company = byDomain.get(domain) ?? {
        domain,
        group: 'added' as const,
        people: [],
        totalPeople: 0,
      };
      if (!company.people.some((person) => person.email === email)) {
        company.people.push({
          email,
          name: suggestion.name?.trim() || undefined,
        });
        company.totalPeople += 1;
      }
      byDomain.set(domain, company);
    }
    return [...byDomain.values()];
  });
  const typed = createMemo((): Target | undefined => {
    const current = entry();
    if (current.kind === 'domain')
      return { kind: 'domain', domain: current.domain, text: query() };
    if (current.kind === 'address')
      return { kind: 'address', address: current.address, text: query() };
    return undefined;
  });
  const listedTarget = (target: Target) =>
    target.kind === 'domain'
      ? rows().some((company) => company.domain === target.domain)
      : rows().some((company) =>
          company.people.some((person) => person.email === target.address)
        );
  /**
   * Why the typed entry can't be shared, known before the server checks it. A
   * row already in the list is found, not added, so it isn't refused here.
   */
  const typedRefusal = createMemo(() => {
    const target = typed();
    return target && !listedTarget(target) ? refusal(target) : undefined;
  });
  // The reason shows once the entry has stood a moment, so typing on through a
  // refused start (a team domain, then a country suffix) doesn't flash it.
  const settledRefusal = debouncedDependent(typedRefusal);
  const addable = createMemo((): Target | undefined => {
    const target = typed();
    if (!target || typedRefusal() || listedTarget(target)) return undefined;
    return target;
  });
  const addLabel = () => {
    const target = addable();
    if (!target) return '';
    return target.kind === 'domain' ? target.domain : target.address;
  };
  const inMail = () => {
    const target = addable();
    if (!target) return false;
    return more().some((company) =>
      target.kind === 'domain'
        ? company.domain === target.domain
        : company.people.some((person) => person.email === target.address)
    );
  };
  // A half-typed address is marked once the person leaves the field or
  // presses Enter, not while they type it; a refused entry as soon as it is
  // whole, in place of an offer to add it.
  const fieldError = () =>
    store.error ??
    (typedRefusal() && typedRefusal() === settledRefusal()
      ? typedRefusal()
      : undefined) ??
    (store.marked && entry().kind === 'invalid_address'
      ? t('crm.shareInvalidAddress')
      : undefined);
  const markInvalid = () => setStore('marked', true);
  const domainRefusal = (domain: string) =>
    refusal({ kind: 'domain', domain, text: domain });
  /** The domains of these rows that may be ticked as a whole. */
  const tickable = (companies: readonly ShareCompany[]) =>
    companies
      .map((company) => company.domain)
      .filter((domain) => !domainRefusal(domain));

  const tick = (target: Target) => {
    if (target.kind === 'domain') {
      setStore('added', 'domains', (domains) =>
        domains.includes(target.domain) ? domains : [...domains, target.domain]
      );
      choose((current) => withCompanies(current, [target.domain], true));
    } else {
      setStore('added', 'addresses', (addresses) =>
        addresses.includes(target.address)
          ? addresses
          : [...addresses, target.address]
      );
      choose((current) => withPeople(current, [target.address], true));
    }
  };

  /** A refused rule is a 4xx; any other failure says nothing about the entry. */
  const validated = async (targets: Target[]) => {
    const result = await props.policySource.validate(
      JSON.stringify({
        schema_version: 1,
        include: targets.map((target) =>
          target.kind === 'domain'
            ? { kind: 'domain', domain: target.domain }
            : { kind: 'address', address: target.address }
        ),
      })
    );
    if (result.isOk()) return 'ok' as const;
    return ruleRefused(result.error)
      ? ('refused' as const)
      : ('failed' as const);
  };

  const notCompany = (target: Target) =>
    target.kind === 'domain'
      ? t('crm.shareNotCompanyDomain', { domain: target.domain })
      : t('crm.shareInvalidAddress');

  /** Ticks what it can and returns each entry it can't, with why. */
  const add = async (targets: Target[]) => {
    // The read names the colleagues' domains the entries are checked against.
    if (read.isLoading) {
      setStore('checking', true);
      await until(() => !read.isLoading);
      setStore('checking', false);
    }
    const refused: { target: Target; message: string }[] = [];
    const unknown: Target[] = [];
    for (const target of targets) {
      const why = refusal(target);
      if (why) {
        refused.push({ target, message: why });
        continue;
      }
      const covering = coveringDomain(
        selection(),
        target.kind === 'domain' ? target.domain : target.address
      );
      if (covering && target.kind === 'address') {
        refused.push({
          target,
          message: t('crm.shareAlreadyIncluded', { domain: covering }),
        });
        continue;
      }
      const listedRow = rows().some((company) =>
        target.kind === 'domain'
          ? company.domain === target.domain
          : company.people.some((person) => person.email === target.address)
      );
      if (listedRow) tick(target);
      else unknown.push(target);
    }
    if (unknown.length === 0) return refused;
    setStore('checking', true);
    const unchecked = (targets: Target[]) => {
      for (const target of targets)
        refused.push({ target, message: t('crm.shareCheckFailed') });
    };
    const whole = await validated(unknown);
    if (whole === 'ok') {
      for (const target of unknown) tick(target);
    } else if (whole === 'failed') {
      unchecked(unknown);
    } else if (unknown.length === 1) {
      refused.push({ target: unknown[0], message: notCompany(unknown[0]) });
    } else {
      for (const [index, target] of unknown.entries()) {
        const one = await validated([target]);
        if (one === 'failed') {
          unchecked(unknown.slice(index));
          break;
        }
        if (one === 'ok') tick(target);
        else refused.push({ target, message: notCompany(target) });
      }
    }
    setStore('checking', false);
    return refused;
  };

  const settle = (
    refused: { target: Target; message: string }[],
    rest: string[]
  ) => {
    const left = [...refused.map((item) => item.target.text), ...rest];
    setStore({ text: left.join(', '), error: leftoverError(refused, left) });
  };

  /** Ticks a row from the mail search, keeping the search. */
  const addFound = async (target: Target) => {
    if (store.checking) return;
    const [refused] = await add([target]);
    if (refused) setStore('error', refused.message);
  };

  const addEntry = async () => {
    const current = entry();
    if (store.checking) return;
    markInvalid();
    if (current.kind === 'domain')
      settle(
        await add([{ kind: 'domain', domain: current.domain, text: query() }]),
        []
      );
    else if (current.kind === 'address')
      settle(
        await add([
          { kind: 'address', address: current.address, text: query() },
        ]),
        []
      );
  };

  const addPasted = async (text: string) => {
    if (store.checking) return;
    const targets: Target[] = [];
    const rest: string[] = [];
    for (const part of splitEmailTargets(text)) {
      const parsed = parseEmailTarget(part);
      if (parsed.kind === 'domain')
        targets.push({ kind: 'domain', domain: parsed.domain, text: part });
      else if (parsed.kind === 'address')
        targets.push({ kind: 'address', address: parsed.address, text: part });
      else rest.push(part);
    }
    settle(await add(targets), rest);
  };

  const rules = () => shareRules(selection(), kept);
  const canSave = () =>
    props.settings.canSave() &&
    !read.isLoading &&
    !store.checking &&
    !fieldError() &&
    !typedRefusal() &&
    rules().include.length > 0 &&
    !sameShareRules(selection(), shared);

  const save = async () => {
    if (!canSave()) return;
    const items = selectedItems(selection());
    props.settings.edit(JSON.stringify(rules(), null, 2));
    if (!(await props.settings.save())) return;
    if (shared) context.feedback.success(t('crm.shareUpdated'));
    else
      context.feedback.success(t('crm.shareStarted'), {
        subtext: items
          ? t('crm.shareStartedDescription', { items })
          : undefined,
      });
    props.onDone();
  };

  let field: HTMLInputElement | undefined;
  onMount(() => {
    if (!isMobile()) field?.focus();
  });

  const companyRow = (company: ShareCompany, fromMail = false) => (
    <CompanyRow
      company={company}
      selection={selection()}
      saved={shared}
      open={store.open.includes(company.domain)}
      onToggleOpen={() =>
        setStore('open', (open) =>
          open.includes(company.domain)
            ? open.filter((domain) => domain !== company.domain)
            : [...open, company.domain]
        )
      }
      onCompany={(on) => {
        if (fromMail && !isRow(company.domain))
          fireAndForget(
            addFound({
              kind: 'domain',
              domain: company.domain,
              text: company.domain,
            }),
            'crm'
          );
        else if (on && domainRefusal(company.domain))
          setStore('notice', domainRefusal(company.domain));
        else choose((current) => withCompanies(current, [company.domain], on));
      }}
      onPerson={(email, on) => {
        if (fromMail && !isListedPerson(email))
          fireAndForget(
            addFound({ kind: 'address', address: email, text: email }),
            'crm'
          );
        else if (
          on &&
          colleagueRefusal({ kind: 'address', address: email, text: email })
        )
          setStore(
            'notice',
            colleagueRefusal({ kind: 'address', address: email, text: email })
          );
        else choose((current) => withPeople(current, [email], on));
      }}
    />
  );

  return (
    <>
      <Panel.Header class="flex-col items-stretch gap-1 px-5 py-3">
        <Dialog.Title class="font-semibold">
          {saved ? t('crm.shareEditTitle') : t('crm.shareChoose')}
        </Dialog.Title>
        <Dialog.Description class="text-sm text-ink-muted">
          {t('crm.sharePickDescription')}
        </Dialog.Description>
      </Panel.Header>
      <Panel.Toolbar class="px-5 py-3">
        <div class="w-full space-y-1">
          <Input
            ref={field}
            type="text"
            size="md"
            inputmode="email"
            autocomplete="off"
            autocapitalize="none"
            spellcheck={false}
            maxLength={MAX_ADDRESS_LENGTH}
            aria-label={t('crm.shareSearchLabel')}
            aria-invalid={fieldError() ? true : undefined}
            aria-describedby={
              fieldError() ? 'crm-share-field-error' : undefined
            }
            placeholder={t('crm.shareSearchPlaceholder')}
            class="w-full"
            value={store.text}
            readOnly={store.checking}
            aria-busy={store.checking ? true : undefined}
            onInput={(event) =>
              setStore({
                text: event.currentTarget.value,
                error: undefined,
                notice: undefined,
                marked: false,
              })
            }
            onBlur={markInvalid}
            onPaste={(event) => {
              const text = event.clipboardData?.getData('text') ?? '';
              if (splitEmailTargets(text).length < 2) return;
              event.preventDefault();
              // What was already typed stays one more entry, not overwritten.
              fireAndForget(
                addPasted(store.text ? `${store.text}\n${text}` : text),
                'crm'
              );
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                fireAndForget(addEntry(), 'crm');
              } else if (event.key === 'Escape' && store.text) {
                event.preventDefault();
                setStore({ text: '', error: undefined, marked: false });
              }
            }}
          />
          <Show when={fieldError() ?? store.notice}>
            {(error) => (
              <p
                id="crm-share-field-error"
                role="alert"
                class="text-xs text-failure"
              >
                {error()}
              </p>
            )}
          </Show>
        </div>
      </Panel.Toolbar>
      <Panel.Body scroll={!isMobile()} class="space-y-3 px-5 py-3">
        <Show
          when={query()}
          fallback={
            <Switch>
              <Match when={read.isLoading}>
                <Skeleton.Root label={t('crm.shareLoading')} class="space-y-3">
                  <For each={[0, 1, 2, 3, 4]}>
                    {() => <Skeleton.Box radius="md" class="h-10 w-full" />}
                  </For>
                </Skeleton.Root>
              </Match>
              <Match when={read.isError}>
                <div role="alert" class="space-y-2 text-sm">
                  <p class="text-failure">{t('crm.shareLoadFailed')}</p>
                  <p class="text-ink-muted">{t('crm.shareLoadFailedHelp')}</p>
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => fireAndForget(read.refetch(), 'crm')}
                  >
                    {t('crm.tryAgain')}
                  </Button>
                </div>
              </Match>
              <Match when={rows().length === 0}>
                <p class="text-sm text-ink-muted">{t('crm.shareEmpty')}</p>
              </Match>
              <Match when={true}>
                <SelectionBar
                  selection={selection()}
                  onSelectAll={() =>
                    choose((current) =>
                      withCompanies(current, tickable(rows()), true)
                    )
                  }
                  onClear={() => choose(() => ({ domains: [], addresses: [] }))}
                />
                <For each={SHARE_GROUPS}>
                  {(group) => {
                    const companies = () =>
                      ordered().filter((company) => company.group === group);
                    const visible = () =>
                      companies().filter((company) => shown().has(company));
                    const folded = () => store.folded.includes(group);
                    return (
                      <Show when={visible().length > 0}>
                        <GroupHeader
                          group={group}
                          count={companies().length}
                          check={groupCheck(selection(), companies())}
                          folded={folded()}
                          onCheck={(on) =>
                            choose((current) =>
                              withCompanies(
                                current,
                                on
                                  ? tickable(companies())
                                  : companies().map(
                                      (company) => company.domain
                                    ),
                                on
                              )
                            )
                          }
                          onFold={() =>
                            setStore('folded', (current) =>
                              current.includes(group)
                                ? current.filter((other) => other !== group)
                                : [...current, group]
                            )
                          }
                        />
                        <Show when={!folded()}>
                          <ul class="space-y-1">
                            <For each={visible()}>
                              {(company) => <li>{companyRow(company)}</li>}
                            </For>
                          </ul>
                        </Show>
                      </Show>
                    );
                  }}
                </For>
                <Show when={ordered().length > store.limit}>
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() =>
                      setStore('limit', (limit) => limit + MORE_ROWS)
                    }
                  >
                    {t('crm.shareShowMore', {
                      count: Math.min(
                        MORE_ROWS,
                        ordered().length - store.limit
                      ),
                    })}
                  </Button>
                </Show>
              </Match>
            </Switch>
          }
        >
          <Show when={addable()}>
            <button
              type="button"
              class="flex w-full items-start gap-3 rounded-lg px-2 py-2 text-left hover:bg-hover focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-50"
              disabled={store.checking || read.isLoading}
              onClick={() => fireAndForget(addEntry(), 'crm')}
            >
              <PlusIcon aria-hidden="true" class="mt-0.5 size-4 shrink-0" />
              <span class="min-w-0 flex-1">
                <span class="block font-medium [overflow-wrap:anywhere]">
                  {t('crm.shareAdd', { target: addLabel() })}
                </span>
                <Show when={store.checking || read.isLoading || !inMail()}>
                  <span class="block text-xs text-ink-muted">
                    {store.checking || read.isLoading
                      ? t('crm.shareAddChecking')
                      : t('crm.shareAddNoMail')}
                  </span>
                </Show>
              </span>
              <Hotkey shortcut="enter" class="text-xs text-ink-muted" />
            </button>
          </Show>
          <Show when={matches().length > 0}>
            <section class="space-y-1">
              <h3 class="text-xs font-medium text-ink-muted">
                {t('crm.shareInYourList')}
              </h3>
              <ul class="space-y-1">
                <For each={matches()}>
                  {(company) => <li>{companyRow(company)}</li>}
                </For>
              </ul>
            </section>
          </Show>
          <Show when={more().length > 0}>
            <section class="space-y-1">
              <h3 class="text-xs font-medium text-ink-muted">
                {t('crm.shareMoreFromMail')}
              </h3>
              <ul class="space-y-1">
                <For each={more()}>
                  {(company) => <li>{companyRow(company, true)}</li>}
                </For>
              </ul>
            </section>
          </Show>
          <Show
            when={!addable() && matches().length === 0 && more().length === 0}
          >
            <p class="text-sm text-ink-muted">{t('crm.shareNoMatches')}</p>
          </Show>
        </Show>
        <PolicyProblem settings={props.settings} onReload={props.onReload} />
      </Panel.Body>
      <Dialog.Footer class="justify-end gap-2 px-5 py-3">
        <Button variant="ghost" onClick={props.onBack}>
          {props.backLabel === 'cancel' ? t('common.cancel') : t('common.back')}
        </Button>
        <Button
          variant="primary"
          disabled={!canSave()}
          onClick={() => fireAndForget(save(), 'crm')}
        >
          {shared ? t('crm.shareSaveEdit') : t('crm.shareSave')}
        </Button>
      </Dialog.Footer>
    </>
  );
}

/**
 * One refused entry says why; one entry left that was never a target reads
 * as the field's own text; several say to fix them.
 */
function leftoverError(
  refused: { message: string }[],
  left: string[]
): string | undefined {
  if (left.length === 0) return undefined;
  const failed = t('crm.shareCheckFailed');
  if (refused.some((item) => item.message === failed)) return failed;
  if (left.length > 1) return t('crm.shareSomeInvalid');
  if (refused[0]) return refused[0].message;
  return parseEmailTarget(left[0]).kind === 'invalid_address'
    ? t('crm.shareInvalidAddress')
    : undefined;
}

/** A write refused because the policy changed, or failed for another reason. */
function PolicyProblem(props: {
  settings: EmailPolicySettings;
  onReload(): void;
}) {
  return (
    <>
      <Show when={props.settings.stale()}>
        <div role="alert" class="flex flex-wrap items-center gap-2 text-sm">
          <span class="text-failure">{t('crm.policyConflictTitle')}</span>
          <Button
            variant="secondary"
            size="sm"
            disabled={props.settings.state.busy}
            onClick={props.onReload}
          >
            {t('crm.shareReload')}
          </Button>
        </div>
      </Show>
      <Show when={props.settings.state.error}>
        {(error) => (
          <p role="alert" class="text-sm text-failure">
            {error()}
          </p>
        )}
      </Show>
    </>
  );
}

function SelectionBar(props: {
  selection: ShareSelection;
  onSelectAll(): void;
  onClear(): void;
}) {
  const label = () => {
    const items = selectedItems(props.selection);
    return items
      ? t('crm.shareSelected', { items })
      : t('crm.shareSelectedNone');
  };
  return (
    <div class="flex flex-wrap items-center justify-between gap-2">
      <p class="text-sm text-ink-muted" aria-live="polite">
        {label()}
      </p>
      <div class="flex gap-1">
        <Button variant="ghost" size="sm" onClick={props.onSelectAll}>
          {t('crm.shareSelectAll')}
        </Button>
        <Button variant="ghost" size="sm" onClick={props.onClear}>
          {t('crm.shareClear')}
        </Button>
      </div>
    </div>
  );
}

function GroupHeader(props: {
  group: ShareGroup;
  count: number;
  check: 'checked' | 'mixed' | 'unchecked';
  folded: boolean;
  onCheck(on: boolean): void;
  onFold(): void;
}) {
  const label = () =>
    t('crm.shareGroupCount', {
      group: groupLabel(props.group),
      count: props.count,
    });
  return (
    <div class="flex items-center gap-2 pt-2">
      <Checkbox
        size="md"
        checked={props.check === 'checked'}
        indeterminate={props.check === 'mixed'}
        onChange={(on) => props.onCheck(on)}
        class="min-w-0"
      >
        <Checkbox.Control />
        <Checkbox.Label class="text-sm font-medium">{label()}</Checkbox.Label>
      </Checkbox>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-expanded={!props.folded}
        aria-label={t('crm.shareGroupToggle', {
          group: groupLabel(props.group),
        })}
        onClick={props.onFold}
      >
        <CaretRightIcon
          aria-hidden="true"
          class="size-3.5 transition-transform"
          classList={{ 'rotate-90': !props.folded }}
        />
      </Button>
    </div>
  );
}

function CompanyRow(props: {
  company: ShareCompany;
  selection: ShareSelection;
  saved: SavedShareRules | undefined;
  open: boolean;
  onToggleOpen(): void;
  onCompany(on: boolean): void;
  onPerson(email: string, on: boolean): void;
}) {
  const check = () => companyCheck(props.selection, props.company);
  const covering = () => coveringDomain(props.selection, props.company.domain);
  const ticked = () => props.selection.domains.includes(props.company.domain);
  const subtext = () => {
    const parent = covering();
    if (parent && !ticked())
      return t('crm.shareIncludedWith', { domain: parent });
    if (stopsSharing(props.selection, props.saved, props.company.domain))
      return t('crm.shareStopsSharing');
    return peopleSummary(props.company);
  };
  return (
    <div class="rounded-lg">
      <div class="flex items-start gap-2 px-1 py-1.5">
        <Checkbox
          size="md"
          checked={check() === 'checked'}
          indeterminate={check() === 'mixed'}
          disabled={!!covering() && !ticked()}
          readOnly={!!covering() && !ticked()}
          onChange={(on) => props.onCompany(on)}
          class="min-w-0 flex-1 items-start"
        >
          <Checkbox.Control class="mt-0.5" />
          <Checkbox.Label class="min-w-0 flex-1">
            <span class="flex items-center gap-1.5">
              <BuildingIcon
                aria-hidden="true"
                class="size-4 shrink-0 text-ink-muted"
              />
              <span class="truncate font-medium">{props.company.domain}</span>
            </span>
            <Show when={subtext()}>
              <span class="block truncate text-xs text-ink-muted">
                {subtext()}
              </span>
            </Show>
          </Checkbox.Label>
        </Checkbox>
        <span class="shrink-0 pt-0.5 text-xs text-ink-muted tabular-nums">
          {shareDate(props.company.lastInteraction)}
        </span>
        <Show when={props.company.people.length > 0}>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-expanded={props.open}
            aria-label={t('crm.sharePeopleAt', {
              domain: props.company.domain,
            })}
            onClick={props.onToggleOpen}
          >
            <CaretRightIcon
              aria-hidden="true"
              class="size-3.5 transition-transform"
              classList={{ 'rotate-90': props.open }}
            />
          </Button>
        </Show>
      </div>
      <Show when={props.open}>
        <div class="space-y-1 pb-2 pl-8">
          <Show when={check() === 'checked'}>
            <p class="text-xs text-ink-muted">
              {t('crm.shareEveryoneIncluded', {
                domain: covering() ?? props.company.domain,
              })}
            </p>
          </Show>
          <ul
            aria-label={t('crm.sharePeopleAt', {
              domain: props.company.domain,
            })}
          >
            <For each={props.company.people}>
              {(person) => (
                <li>
                  <Checkbox
                    size="sm"
                    checked={
                      check() === 'checked' ||
                      props.selection.addresses.includes(person.email)
                    }
                    disabled={check() === 'checked'}
                    readOnly={check() === 'checked'}
                    onChange={(on) => props.onPerson(person.email, on)}
                    class="w-full py-1"
                  >
                    <Checkbox.Control />
                    <Checkbox.Label class="min-w-0 flex-1 text-sm">
                      <Show
                        when={person.name}
                        fallback={<span class="truncate">{person.email}</span>}
                      >
                        <span class="truncate">
                          {person.name}{' '}
                          <span class="text-ink-muted">{person.email}</span>
                        </span>
                      </Show>
                    </Checkbox.Label>
                  </Checkbox>
                </li>
              )}
            </For>
          </ul>
          <Show when={props.company.totalPeople > props.company.people.length}>
            <p class="text-xs text-ink-muted">
              {t('crm.shareMorePeople', {
                count: props.company.totalPeople - props.company.people.length,
              })}
            </p>
          </Show>
        </div>
      </Show>
    </div>
  );
}
