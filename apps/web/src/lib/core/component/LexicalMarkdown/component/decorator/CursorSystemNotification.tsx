/**
 * The card a Cursor `<system_notification>` renders as: an event that
 * happened to the session — a CI run finishing, a thread reply, a timer —
 * rather than something a person typed. Cursor writes these into the prompt
 * stream when a run subscribes to something outside the conversation; see
 * `CursorSystemNotificationNode` for the wire shape.
 *
 * The attributes Cursor sends are not a fixed schema, so the card knows the
 * handful worth a face (repository, branch, commit, pull request, checks, a
 * status word, who did it) and lists whatever else it carried as plain
 * `name: value` chips, hiding only the subscription bookkeeping nobody reads.
 *
 * The body can be a whole GitHub comment: Cursor escapes it as XML text and
 * it is GitHub markdown, HTML and all. The card decodes it, renders it the way
 * the PR block renders comments (`normalizeGithubMarkdown` into static
 * markdown), and keeps a long one collapsed until asked.
 */

import { usePullRequestOpener } from '@app/features/block-pr/hooks/usePullRequestOpener';
import { githubDisplayLogin } from '@app/features/block-pr/util/githubMarkdown';
import { parseGithubPrUrl } from '@app/features/block-pr/util/prKey';
import { openExternalUrl } from '@core/util/url';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import BellIcon from '@icon/system/regular/bell.svg';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import GitBranchIcon from '@icon/system/regular/git-branch.svg';
import GitCommitIcon from '@icon/system/regular/git-commit.svg';
import GitPullRequestIcon from '@icon/system/regular/git-pull-request.svg';
import TimerIcon from '@icon/system/regular/timer.svg';
import XCircleIcon from '@icon/system/regular/x-circle.svg';
import {
  type CursorSystemNotificationDecoratorProps,
  normalizeGithubMarkdown,
} from '@macro-inc/lexical-core';
import GithubLogoIcon from '@phosphor/github-logo.svg';
import SlackLogoIcon from '@phosphor/slack-logo.svg';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Button, Card, cn } from '@ui';
import {
  type Component,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match, P } from 'ts-pattern';
import { StaticMarkdown, StaticMarkdownContext } from '../core/StaticMarkdown';

/** How the source names itself in the card's header. */
export function sourceLabel(source: string): string {
  return match(source.toLowerCase())
    .with('github', () => 'GitHub')
    .with('slack', () => 'Slack')
    .with('linear', () => 'Linear')
    .with('timer', () => 'Timer')
    .otherwise(() =>
      source ? source.charAt(0).toUpperCase() + source.slice(1) : 'System'
    );
}

function sourceIcon(source: string): Component<{ class?: string }> {
  return match(source.toLowerCase())
    .with('github', () => GithubLogoIcon)
    .with('slack', () => SlackLogoIcon)
    .with('timer', () => TimerIcon)
    .otherwise(() => BellIcon);
}

/**
 * What kind of event this was, from Cursor's `subscriptionType`
 * (`github:ci:branch`, `slack:thread`, `linear:issue`, `timer`). Unknown
 * types read as their words.
 */
export function kindLabel(subscriptionType: string | undefined): string {
  if (!subscriptionType) return 'Notification';
  return match(subscriptionType)
    .with('github:ci', 'github:ci:branch', 'github:ci:pr', () => 'CI checks')
    .with(
      'github:pr',
      'github:pull_request',
      P.string.startsWith('github:pull_request:'),
      () => 'Pull request'
    )
    .with('slack:thread', () => 'Thread reply')
    .with('slack:channel', () => 'Channel message')
    .with('linear:issue', () => 'Issue update')
    .with('linear:comment', () => 'Issue comment')
    .with('timer', () => 'Timer')
    .otherwise((type) => {
      const words = type.split(/[:_-]+/).filter(Boolean);
      const label = words.slice(1).join(' ') || words.join(' ');
      return label.charAt(0).toUpperCase() + label.slice(1);
    });
}

/**
 * The header's event name: the subscription's kind, sharpened to a comment
 * when the event points at one.
 */
export function eventLabel(attributes: Record<string, string>): string {
  const kind = kindLabel(attributes.subscriptionType);
  return kind === 'Pull request' && attributes.commentUrl
    ? 'Pull request comment'
    : kind;
}

/** Who raised the event, as GitHub shows a login (`coderabbitai`, not `coderabbitai[bot]`). */
export function senderLabel(
  source: string,
  attributes: Record<string, string>
): string | undefined {
  const sender = attributes.sender?.trim();
  if (!sender) return undefined;
  return source.toLowerCase() === 'github'
    ? githubDisplayLogin(sender)
    : sender;
}

/**
 * The status word the header pill shows. A pull request event's `action`
 * counts when it says more than that something new arrived.
 */
export function conclusionWord(
  attributes: Record<string, string>
): string | undefined {
  const action = attributes.action;
  return (
    attributes.conclusion ??
    attributes.status ??
    (action && action !== 'created' && action !== 'opened' ? action : undefined)
  );
}

const XML_ENTITY = /&(lt|gt|quot|apos|amp|#39|#x27);/g;
const XML_ENTITIES: Record<string, string> = {
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  amp: '&',
  '#39': "'",
  '#x27': "'",
};

/**
 * The body as its author wrote it. Cursor writes it as XML text, so `<`
 * arrives as `&lt;`; decoding in one pass keeps an escaped `&amp;lt;` as the
 * `&lt;` its author wrote.
 */
export function decodeNotificationText(text: string): string {
  return text.replace(
    XML_ENTITY,
    (entity, name: string) => XML_ENTITIES[name] ?? entity
  );
}

/**
 * A GitHub body as markdown: GitHub markdown, cleaned as the PR block cleans
 * comments (HTML comments dropped, `<details>` kept, images and links turned
 * into markdown). Other sources' bodies stay plain text: Slack's mrkdwn is not
 * markdown, and a third party's text should not become Macro chips.
 */
export function notificationMarkdown(text: string): string {
  return normalizeGithubMarkdown(decodeNotificationText(text));
}

type Tone = 'success' | 'failure' | 'neutral';

/** The tone a status word carries: green for a pass, red for anything that went wrong. */
export function conclusionTone(conclusion: string | undefined): Tone {
  return match(conclusion?.toLowerCase())
    .with('success', 'passed', 'completed', 'merged', () => 'success' as const)
    .with(
      'failure',
      'failed',
      'error',
      'cancelled',
      'canceled',
      'timed_out',
      'action_required',
      () => 'failure' as const
    )
    .otherwise(() => 'neutral' as const);
}

function conclusionLabel(conclusion: string): string {
  const words = conclusion.replace(/[_-]+/g, ' ').toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function safeHttpUrl(value: string): string | undefined {
  try {
    const url = new URL(value);
    return url.protocol === 'https:' || url.protocol === 'http:'
      ? url.href
      : undefined;
  } catch {
    return undefined;
  }
}

/** A repository as Cursor spells it (`github.com/org/repo`, sometimes with a scheme) as a URL. */
function repositoryUrl(repo: string): string | undefined {
  const value = repo.trim();
  return safeHttpUrl(
    /^[a-z][a-z\d+.-]*:/i.test(value) ? value : `https://${value}`
  );
}

/** `github.com/org/repo` reads as `org/repo`; anything else is left alone. */
function repositoryName(repo: string): string {
  return repo.replace(/^(?:[a-z]+:\/\/)?(?:www\.)?github\.com\//i, '');
}

/** Attributes the card renders with their own face, or deliberately not at all. */
const FEATURED = new Set([
  'repo',
  'repository',
  'branch',
  'commit',
  'sha',
  'checks',
  'conclusion',
  'status',
  'action',
  'pr',
  'sender',
  'url',
  'link',
  'commentUrl',
  'subscriptionId',
  'subscriptionType',
]);

type Detail = {
  label: string;
  icon?: Component<{ class?: string }>;
  href?: string;
  title?: string;
  /** A GitHub pull request: opens as a mention does, in-app once synced. */
  pullRequest?: boolean;
};

/** The footer chips, in reading order. */
export function details(attributes: Record<string, string>): Detail[] {
  const repo = attributes.repo ?? attributes.repository;
  const sha = attributes.commit ?? attributes.sha;
  const repoHref = repo ? repositoryUrl(repo) : undefined;
  const chips: Detail[] = [];
  if (repo) {
    chips.push({
      label: repositoryName(repo),
      icon: GithubLogoIcon,
      href: repoHref,
    });
  }
  if (attributes.branch) {
    chips.push({ label: attributes.branch, icon: GitBranchIcon });
  }
  if (sha) {
    chips.push({
      label: sha.slice(0, 7),
      icon: GitCommitIcon,
      title: sha,
      href: repoHref
        ? `${repoHref.replace(/\/$/, '')}/commit/${encodeURIComponent(sha)}`
        : undefined,
    });
  }
  if (attributes.pr) {
    chips.push(pullRequestChip(attributes.pr));
  }
  if (attributes.checks) {
    const count = Number(attributes.checks);
    chips.push({
      label: Number.isFinite(count)
        ? `${count} ${count === 1 ? 'check' : 'checks'}`
        : attributes.checks,
    });
  }
  const link = attributes.url ?? attributes.link ?? attributes.commentUrl;
  if (link) {
    const href = safeHttpUrl(link);
    if (href) chips.push({ label: 'Open', icon: ArrowUpRightIcon, href });
  }
  for (const [name, value] of Object.entries(attributes)) {
    if (FEATURED.has(name) || !value) continue;
    chips.push({ label: `${name}: ${value}` });
  }
  return chips;
}

/**
 * A pull request as `#N`. A GitHub URL opens in its PR view once Macro has
 * synced it, otherwise on GitHub.
 */
function pullRequestChip(pr: string): Detail {
  const href = safeHttpUrl(pr.trim());
  const reference = href ? parseGithubPrUrl(href) : null;
  if (reference) {
    return {
      label: `#${reference.number}`,
      icon: GitPullRequestIcon,
      href,
      title: `${reference.owner}/${reference.repo}#${reference.number}`,
      pullRequest: true,
    };
  }
  const number = pr.trim().replace(/^#/, '');
  return {
    label: /^\d+$/.test(number) ? `#${number}` : pr,
    icon: GitPullRequestIcon,
    href,
  };
}

function DetailChip(props: { detail: Detail }) {
  const pullRequests = usePullRequestOpener();
  const href = () => props.detail.href;
  const pullRequestUrl = () =>
    props.detail.pullRequest ? props.detail.href : undefined;
  const chipClass = (interactive: boolean) =>
    cn(
      'inline-flex max-w-full items-center gap-1 rounded-md border border-edge-frame px-1.5 py-0.5 text-xs text-ink-muted',
      interactive &&
        'pointer-events-auto no-underline outline-none transition-colors hover:border-edge hover:text-ink focus-visible:text-ink'
    );
  const face = () => (
    <>
      <Show when={props.detail.icon}>
        {(icon) => <Dynamic component={icon()} class="size-3 shrink-0" />}
      </Show>
      <span class="truncate">{props.detail.label}</span>
    </>
  );
  return (
    <Show
      when={pullRequestUrl()}
      fallback={
        <Dynamic
          component={href() ? 'a' : 'span'}
          href={href()}
          title={props.detail.title ?? href()}
          class={chipClass(!!href())}
          // The card sits in an editor: a click is an action, not a caret target.
          onMouseDown={(event: MouseEvent) => {
            if (href()) event.preventDefault();
          }}
          onClick={(event: MouseEvent) => {
            const target = href();
            if (!target) return;
            event.preventDefault();
            openExternalUrl(target);
          }}
        >
          {face()}
        </Dynamic>
      }
    >
      {(url) => (
        // A pull request opens as other Macro items do (its PR view once
        // synced: Shift beside, Cmd or Ctrl a new tab), so it is a button.
        <button
          type="button"
          title={props.detail.title ?? url()}
          class={chipClass(true)}
          onPointerEnter={() => pullRequests.prefetch({ url: url() })}
          onFocus={() => pullRequests.prefetch({ url: url() })}
          {...useSplitNavigationHandler<HTMLButtonElement>((event) =>
            pullRequests.open({ url: url() }, event)
          )}
        >
          {face()}
        </button>
      )}
    </Show>
  );
}

/** How tall a body may be once it collapses behind Show more. */
const BODY_MAX_HEIGHT = 240;
/**
 * How much taller than that a body may be and still show whole, so Show more
 * never opens on a line or two.
 */
const BODY_SLACK = 60;

export function CursorSystemNotification(
  props: CursorSystemNotificationDecoratorProps
) {
  const conclusion = () => conclusionWord(props.attributes);
  const tone = () => conclusionTone(conclusion());
  const chips = () => details(props.attributes);
  const sender = () => senderLabel(props.source, props.attributes);
  const isGithub = () => props.source.toLowerCase() === 'github';

  // The body is clamped from its first paint (to the cap plus the slack), so
  // a long one never renders full height and then shrinks far; once it
  // measures past that it settles at the cap, fades out and offers Show more.
  const [expanded, setExpanded] = createSignal(false);
  const [overflowing, setOverflowing] = createSignal(false);
  const collapsed = () => !expanded() && overflowing();
  let body: HTMLDivElement | undefined;
  let frame = 0;
  onMount(() => {
    createResizeObserver(
      () => body,
      () => {
        // Next frame: the answer resizes the box, which inside the observer's
        // own callback would be a resize loop.
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(() => {
          if (body) {
            setOverflowing(body.scrollHeight > BODY_MAX_HEIGHT + BODY_SLACK);
          }
        });
      }
    );
  });
  onCleanup(() => cancelAnimationFrame(frame));

  return (
    <Card
      variant="raised"
      role="region"
      data-system-notification={props.source}
      aria-label={`${sourceLabel(props.source)} notification`}
      class="my-1.5 max-w-full overflow-hidden"
    >
      <div class="flex items-start gap-3 px-3 pt-3">
        <div class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-accent-bg text-ink-muted">
          <Dynamic component={sourceIcon(props.source)} class="size-4" />
        </div>
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs leading-5 text-ink-muted">
            <span class="font-medium text-ink">
              {sourceLabel(props.source)}
            </span>
            <span aria-hidden="true">·</span>
            <span>{eventLabel(props.attributes)}</span>
            <Show when={sender()}>
              {(name) => (
                <>
                  <span aria-hidden="true">·</span>
                  <span data-notification-sender class="min-w-0 truncate">
                    {name()}
                  </span>
                </>
              )}
            </Show>
            <Show when={conclusion()}>
              {(word) => (
                <span
                  data-tone={tone()}
                  class={cn(
                    'ml-auto inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium',
                    match(tone())
                      .with('success', () => 'bg-success-bg text-success-ink')
                      .with('failure', () => 'bg-failure-bg text-failure-ink')
                      .with('neutral', () => 'bg-accent-bg text-ink-muted')
                      .exhaustive()
                  )}
                >
                  {match(tone())
                    .with('success', () => <CheckCircleIcon class="size-3.5" />)
                    .with('failure', () => <XCircleIcon class="size-3.5" />)
                    .with('neutral', () => null)
                    .exhaustive()}
                  {conclusionLabel(word())}
                </span>
              )}
            </Show>
          </div>
          <Show when={props.text.trim()}>
            <div
              ref={body}
              data-notification-body
              data-collapsed={collapsed() ? '' : undefined}
              class="pointer-events-auto mt-0.5 min-w-0 overflow-x-auto whitespace-normal text-sm leading-5 [overflow-wrap:anywhere] [&_.md-p:first-child]:mt-0 [&_.md-p:last-child]:mb-0"
              classList={{ 'overflow-y-hidden': !expanded() }}
              // Opening a <details> inside opens the card too, so what it
              // reveals is not hidden under the fade.
              onClick={(event) => {
                if ((event.target as Element).closest?.('summary')) {
                  setExpanded(true);
                }
              }}
              style={{
                'max-height': expanded()
                  ? undefined
                  : `${overflowing() ? BODY_MAX_HEIGHT : BODY_MAX_HEIGHT + BODY_SLACK}px`,
                'mask-image': collapsed()
                  ? 'linear-gradient(to bottom, black calc(100% - 32px), transparent 100%)'
                  : undefined,
                '-webkit-mask-image': collapsed()
                  ? 'linear-gradient(to bottom, black calc(100% - 32px), transparent 100%)'
                  : undefined,
              }}
            >
              <Show
                when={isGithub()}
                fallback={
                  <p class="whitespace-pre-wrap">
                    {decodeNotificationText(props.text.trim())}
                  </p>
                }
              >
                <StaticMarkdownContext>
                  <StaticMarkdown
                    markdown={notificationMarkdown(props.text)}
                    target="internal"
                  />
                </StaticMarkdownContext>
              </Show>
            </div>
          </Show>
        </div>
      </div>
      <Show when={chips().length > 0 || overflowing()}>
        <div class="flex flex-wrap items-center gap-1.5 px-3 pb-3 pt-2">
          <For each={chips()}>{(detail) => <DetailChip detail={detail} />}</For>
          <Show when={overflowing()}>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              class="pointer-events-auto ml-auto"
              aria-expanded={expanded()}
              // The card sits in an editor: a press is an action, not a caret target.
              onMouseDown={(event: MouseEvent) => event.preventDefault()}
              onClick={() => setExpanded(!expanded())}
            >
              {expanded() ? 'Show less' : 'Show more'}
            </Button>
          </Show>
        </div>
      </Show>
    </Card>
  );
}
