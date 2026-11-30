import { formatLocale, t } from '@app/lib/i18n';
import { GithubLabelPills } from '@entity/components/GithubLabelPill';
import { CheckStateIcon } from '@entity/composed/list-entity/foreign';
import GithubLogo from '@icon/mcp-github.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import GitBranch from '@icon/system/regular/git-branch.svg';
import Stack from '@icon/system/regular/stack.svg';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Avatar, Button, cn, Layer } from '@ui';
import {
  createSignal,
  For,
  type JSX,
  Match,
  Show,
  Switch,
  splitProps,
} from 'solid-js';
import { PrPriorityIcon } from '../../component/PrLinks';
import { PrStatusIcon } from '../../component/PrStatus';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import {
  prLifecycleStatus,
  prStatusBand,
  prStatusTint,
} from '../../primitives/pr-page-state';
import { githubAvatarUrl } from '../../util/githubMarkdown';
import { prHtmlUrl } from '../../util/prKey';

const BAND_GRADIENT = `linear-gradient(in oklch 180deg,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 1), transparent) 0%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.70), transparent) 12%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.46), transparent) 25%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.25), transparent) 40%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.11), transparent) 55%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.04), transparent) 70%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0), transparent) 85%)`;
const STRIP_GRADIENT = `linear-gradient(in oklch 180deg,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 1), transparent) 0%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.62), transparent) 30%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.30), transparent) 60%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.08), transparent) 100%)`;
const PHONE_GLOW = `radial-gradient(ellipse 102.56% 450px at 50% 0 in oklch,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 1), transparent) 0%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.72), transparent) 20%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.42), transparent) 40%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.18), transparent) 60%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0.05), transparent) 80%,
  color-mix(in oklab, var(--tint) calc(var(--peak) * 0), transparent) 100%)`;

/** B paints desktop band/strip; D paints a screen-anchored phone glow. */
export function PrStatusFade(props: {
  page?: PrPageReadModel;
  strip?: boolean;
  glow?: boolean;
}) {
  const tint = () =>
    prStatusTint(
      props.page
        ? prStatusBand({
            ...props.page.pullRequest,
            reviewers: props.page.reviewers,
          })
        : 'draft'
    );
  const background = () => {
    if (props.glow) return PHONE_GLOW;
    return props.strip ? STRIP_GRADIENT : BAND_GRADIENT;
  };
  return (
    <div
      data-pr-status-fade={props.strip ? 'strip' : 'band'}
      data-pr-gradient={props.glow ? 'glow' : props.strip ? 'strip' : 'band'}
      aria-hidden="true"
      class="pointer-events-none absolute inset-x-0 top-0 h-full [--peak:var(--peak-light)] dark:[--peak:var(--peak-dark)]"
      style={{
        ...tint(),
        height: props.glow
          ? 'max(450px, var(--pr-band-height, 0px))'
          : props.strip
            ? undefined
            : 'var(--pr-band-height)',
        'background-image': background(),
      }}
    />
  );
}

export function PrGithubAvatar(props: {
  login: string;
  size?: 'sm' | 'md' | 'fill';
  class?: string;
}) {
  return (
    <Avatar size={props.size ?? 'md'} class={props.class}>
      <Avatar.Image src={githubAvatarUrl(props.login)} alt="" />
      <Avatar.Fallback>{props.login.slice(0, 1).toUpperCase()}</Avatar.Fallback>
    </Avatar>
  );
}

export function PrOpenedDate(props: {
  value?: string | null;
  opened?: boolean;
  class?: string;
}) {
  const date = () => {
    const parsed = Date.parse(props.value ?? '');
    return Number.isFinite(parsed) ? new Date(parsed) : undefined;
  };
  return (
    <Show when={date()}>
      {(value) => {
        const label = () =>
          new Intl.DateTimeFormat(formatLocale(), {
            month: 'short',
            day: 'numeric',
          }).format(value());
        return (
          <time datetime={props.value ?? undefined} class={props.class}>
            {props.opened ? t('prPage.openedOn', { date: label() }) : label()}
          </time>
        );
      }}
    </Show>
  );
}

export function PrChecksStatusIcon(props: {
  page: PrPageReadModel;
  onClick: (trigger: HTMLButtonElement) => void;
  size?: 'md' | 'strip';
}) {
  const checks = () => props.page.checks;
  const total = () => props.page.pullRequest.checks?.length ?? 0;
  const state = () => {
    if (checks().failed > 0) return 'failure';
    if (checks().pending > 0) return 'running';
    if (checks().passed > 0) return 'success';
    return total() > 0 ? 'skipped' : 'none';
  };
  const label = () =>
    t('prPage.checksSummary', { count: checks().passed, total: total() });
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      aria-label={label()}
      tooltip={label()}
      onClick={(event) => props.onClick(event.currentTarget)}
    >
      <CheckStateIcon
        state={state()}
        circle
        size={props.size === 'strip' ? 'lg' : 'md'}
      />
    </Button>
  );
}

export function PrStackPill(
  props: JSX.ButtonHTMLAttributes<HTMLButtonElement> & { page: PrPageReadModel }
) {
  const [local, rest] = splitProps(props, ['page', 'class']);
  return (
    <Show when={props.page.stack}>
      {(stack) => (
        <Layer depth={2}>
          <button
            {...rest}
            type="button"
            class={cn(
              'inline-flex h-7 shrink-0 items-center gap-1.5 rounded-full border border-edge-button bg-control not-touch:elevated pl-1.25 pr-2.75 text-xs text-ink not-touch:hover:overlay-hover active:overlay-active touch:h-9 touch:pl-1.75 touch:pr-3.25 touch:text-sm',
              local.class
            )}
            aria-label={t('prPage.stack')}
          >
            <Stack class="size-4 touch:size-5" />
            <span>
              {stack().position}/{stack().total}
            </span>
          </button>
        </Layer>
      )}
    </Show>
  );
}

export function PrTitleRow(props: {
  page: PrPageReadModel;
  onChecks: (trigger: HTMLButtonElement) => void;
  stack?: JSX.Element;
}) {
  return (
    <div class="flex min-w-0 items-start gap-2.5 touch:gap-2">
      <PrStatusIcon
        status={prLifecycleStatus(props.page.pullRequest)}
        class="mt-1 size-6 shrink-0 touch:size-5"
      />
      <div class="min-w-0 flex-1">
        <h1 class="ph-no-capture inline text-2xl font-semibold leading-snug touch:text-xl">
          {props.page.pullRequest.name}{' '}
          <span class="inline-flex align-middle">
            <PrChecksStatusIcon page={props.page} onClick={props.onChecks} />
          </span>
        </h1>
      </div>
      {props.stack}
    </div>
  );
}

export function PrMiddleBranch(props: { name: string; class?: string }) {
  return (
    <span
      class={cn('inline-flex min-w-0 font-mono', props.class)}
      title={props.name}
    >
      <span class="truncate">{props.name.slice(0, -12)}</span>
      <span class="shrink-0">{props.name.slice(-12)}</span>
    </span>
  );
}

export function PrBranchPill(
  props: JSX.ButtonHTMLAttributes<HTMLButtonElement> & {
    page: PrPageReadModel;
    trailing?: JSX.Element;
  }
) {
  const [local, rest] = splitProps(props, ['page', 'trailing', 'class']);
  return (
    <Show when={props.page.headBranch}>
      {(head) => (
        <Layer depth={2}>
          <button
            {...rest}
            type="button"
            class={cn(
              'inline-flex h-7 min-w-0 max-w-full items-center gap-1.5 rounded-full border border-edge-button bg-control not-touch:elevated pl-1.25 text-xs text-ink not-touch:hover:overlay-hover active:overlay-active touch:h-9 touch:pl-1.75 touch:text-sm',
              props.page.baseIsDefault
                ? 'pr-1.25 touch:pr-1.75'
                : 'pr-2.75 touch:pr-3.25',
              local.class
            )}
            aria-label={t('prPage.branch')}
          >
            <GitBranch class="size-4 touch:size-5 shrink-0" />
            <PrMiddleBranch name={head()} class="max-w-[220px]" />
            <Show
              when={props.page.baseIsDefault === false && props.page.baseBranch}
            >
              {(base) => (
                <>
                  <span aria-hidden="true" class="text-ink-muted">
                    →
                  </span>
                  <PrMiddleBranch
                    name={base()}
                    class="max-w-[160px] text-ink-muted"
                  />
                </>
              )}
            </Show>
            {props.trailing}
          </button>
        </Layer>
      )}
    </Show>
  );
}

export function PrMetadataPills(props: {
  page: PrPageReadModel;
  branch?: JSX.Element;
  stack?: JSX.Element;
  onTask: (id: string, event: MouseEvent) => void;
}) {
  return (
    <div class="flex min-w-0 flex-wrap items-center gap-2 text-xs text-ink-muted touch:text-sm">
      <Show when={props.page.pullRequest.authorLogin}>
        {(login) => (
          <Layer depth={2}>
            <a
              href={`https://github.com/${login()}`}
              target="_blank"
              rel="noreferrer"
              class="inline-flex h-7 min-w-0 items-center gap-1.5 rounded-full border border-edge-button bg-control not-touch:elevated pl-1.25 pr-2.75 text-ink not-touch:hover:overlay-hover active:overlay-active touch:h-9 touch:pl-1.75 touch:pr-3.25 touch:text-sm"
            >
              <span class="flex size-4 shrink-0 items-center justify-center touch:size-5">
                <PrGithubAvatar login={login()} size="fill" />
              </span>
              <span class="truncate">{login()}</span>
              <PrOpenedDate
                value={props.page.githubCreatedAt}
                class="text-ink-muted"
              />
            </a>
          </Layer>
        )}
      </Show>
      <PrGithubLinkPill page={props.page} />
      <span class="contents touch:[&:has(button)]:flex touch:[&:has(button)]:w-full">
        {props.branch}
      </span>
      <For each={props.page.links?.tasks}>
        {(task) => (
          <Layer depth={2}>
            <button
              type="button"
              class="inline-flex h-7 min-w-0 max-w-full items-center gap-1.5 rounded-full border border-edge-button bg-control not-touch:elevated pl-1.25 pr-2.75 text-ink not-touch:hover:overlay-hover active:overlay-active touch:h-9 touch:pl-1.75 touch:pr-3.25 touch:text-sm"
              onClick={(event) => props.onTask(task.id, event)}
            >
              <PrPriorityIcon
                priority={task.priority}
                class="size-4 touch:size-5 shrink-0"
              />
              <span class="truncate">{task.name}</span>
            </button>
          </Layer>
        )}
      </For>
      <GithubLabelPills
        labels={props.page.pullRequest.labels ?? []}
        class="contents"
        pillClass="h-7 text-xs touch:h-9 touch:text-sm"
      />
      {props.stack}
    </div>
  );
}

/** Drop complete GitHub path segments only when the full link cannot fit its row. */
export function PrGithubLinkPill(props: { page: PrPageReadModel }) {
  const [anchor, setAnchor] = createSignal<HTMLAnchorElement>();
  const [full, setFull] = createSignal<HTMLSpanElement>();
  const [repo, setRepo] = createSignal<HTMLSpanElement>();
  const [mode, setMode] = createSignal<'full' | 'repo' | 'number'>('full');
  // Layer's display-contents wrapper has no box; measure the actual pill row.
  const parent = () =>
    anchor()?.parentElement?.closest<HTMLElement>(':not([data-layer])');
  createResizeObserver(
    () =>
      [parent(), full(), repo()].filter(
        (element): element is HTMLElement => element != null
      ),
    () => {
      const row = parent();
      const whole = full();
      const repository = repo();
      if (!row || !whole || !repository) return;
      if (whole.getBoundingClientRect().width <= row.clientWidth)
        setMode('full');
      else if (repository.getBoundingClientRect().width <= row.clientWidth)
        setMode('repo');
      else setMode('number');
    }
  );
  return (
    <Layer depth={2}>
      <a
        ref={setAnchor}
        href={props.page.pullRequest.url ?? prHtmlUrl(props.page.prRef)}
        target="_blank"
        rel="noreferrer"
        aria-label={`${props.page.prRef.owner}/${props.page.prRef.repo}#${props.page.prRef.number}`}
        class="relative inline-flex h-7 max-w-full items-center gap-1.5 whitespace-nowrap rounded-full border border-edge-button bg-control not-touch:elevated px-1.25 text-ink not-touch:hover:overlay-hover active:overlay-active touch:h-9 touch:px-1.75"
      >
        <GithubLogo class="size-4 touch:size-5 shrink-0" />
        <span class="inline-flex min-w-0">
          <Switch>
            <Match when={mode() === 'full'}>
              <span>
                {props.page.prRef.owner}/{props.page.prRef.repo}
              </span>
            </Match>
            <Match when={mode() === 'repo'}>
              <span>{props.page.prRef.repo}</span>
            </Match>
          </Switch>
          <span class="text-ink">#{props.page.prRef.number}</span>
        </span>
        <ArrowSquareOut class="size-4 touch:size-5 shrink-0" />
        <span
          ref={setFull}
          aria-hidden="true"
          class="pointer-events-none invisible fixed left-0 top-0 inline-flex w-max items-center gap-1.5 px-1.5 touch:px-2"
        >
          <GithubLogo class="size-4 touch:size-5 shrink-0" />
          <span>
            {props.page.prRef.owner}/{props.page.prRef.repo}#
            {props.page.prRef.number}
          </span>
          <ArrowSquareOut class="size-4 touch:size-5 shrink-0" />
        </span>
        <span
          ref={setRepo}
          aria-hidden="true"
          class="pointer-events-none invisible fixed left-0 top-0 inline-flex w-max items-center gap-1.5 px-1.5 touch:px-2"
        >
          <GithubLogo class="size-4 touch:size-5 shrink-0" />
          <span>
            {props.page.prRef.repo}#{props.page.prRef.number}
          </span>
          <ArrowSquareOut class="size-4 touch:size-5 shrink-0" />
        </span>
      </a>
    </Layer>
  );
}
