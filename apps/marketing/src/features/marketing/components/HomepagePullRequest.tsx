import GitMerge from '@icon/system/regular/git-merge.svg';
import { Button } from '@ui/components/Button';
import { createEffect, createSignal, lazy, Show, Suspense } from 'solid-js';
import { createVisible } from '../../../app/utils/utilVisible';
import { DEPLOY_RESULT, DEPLOY_SESSION_ID } from '../core/deploy-agent-demo';
import { DemoAgentChip } from './DemoAgentChip';
import { PrStatusIcon } from './DemoPrDocument';
import { HomepageConversation } from './HomepageConversation';
import './homepage-agent-trace.css';

const AgentTrace = lazy(() => import('./HomepageAgentTrace'));

export default function HomepagePullRequest() {
  const [view, setView] = createSignal<'trace' | 'pr'>();
  const [merged, setMerged] = createSignal(false);
  let host!: HTMLDivElement;
  let card!: HTMLDivElement;
  const visible = createVisible(() => card, '0px');
  const [revealed, setRevealed] = createSignal(false);
  createEffect(() => {
    if (visible()) setRevealed(true);
  });
  let opener: HTMLElement | undefined;
  const open = (next: 'trace' | 'pr', trigger?: HTMLElement) => {
    opener =
      trigger ??
      (document.activeElement instanceof HTMLElement &&
      host.contains(document.activeElement)
        ? document.activeElement
        : (host.querySelector<HTMLElement>('[data-magic-chip]') ?? undefined));
    setView(next);
  };
  const prLink = (detailed = false) => (
    <button
      type="button"
      class="homepage-agent-pr-link"
      aria-label="View pull request #482"
      aria-haspopup="dialog"
      onClick={(event) => open('pr', event.currentTarget)}
    >
      <PrStatusIcon
        status={merged() ? 'merged' : 'open'}
        class="size-4 shrink-0"
      />
      <span class={detailed ? 'demo-cursor-pr-title' : undefined}>
        {detailed ? '#482 · Fix flaky deploy pipeline' : 'PR #482'}
      </span>
      <Show when={detailed}>
        <span class="demo-cursor-pr-stats">
          <span>+38</span>
          <span>−12</span>
        </span>
      </Show>
    </button>
  );
  return (
    <div ref={host} class="homepage-agent-story">
      <HomepageConversation
        messages={[
          {
            person: 'teo',
            text: (
              <>
                I’ve started {prLink()} to fix the flaky deploy pipeline.{' '}
                <span class="homepage-person-mention">@Grok Build</span>,
                investigate the failures and build the fix on this branch.
              </>
            ),
          },
          {
            person: 'cursor',
            text: 'On it. I’ll work on your branch, fix the failures, and run the tests.',
            reply: (
              <>
                <div
                  ref={card}
                  class="homepage-agent-chip homepage-enter"
                  data-reveal={revealed() ? 'visible' : 'waiting'}
                  onFocusIn={() => setRevealed(true)}
                >
                  <DemoAgentChip
                    agentSessionId={DEPLOY_SESSION_ID}
                    requester="Teo"
                    showRequest={false}
                    request="@Grok Build, investigate the failures and build the fix on this branch."
                    markdown={DEPLOY_RESULT}
                    pullRequest={prLink(true)}
                    headerActions={
                      <Button
                        variant="success"
                        size="sm"
                        noTouchResize
                        class="homepage-agent-merge"
                        aria-label={
                          merged()
                            ? 'Sample pull request merged'
                            : 'Merge sample pull request'
                        }
                        disabled={merged()}
                        onClick={() => setMerged(true)}
                      >
                        <GitMerge class="size-3" />
                        {merged() ? 'Merged' : 'Merge'}
                      </Button>
                    }
                    onOpen={() => open('trace')}
                  />
                </div>
              </>
            ),
          },
        ]}
      />
      <Show when={view()}>
        <Suspense>
          <AgentTrace
            view={view() ?? 'trace'}
            merged={merged()}
            onView={setView}
            onClose={() => setView(undefined)}
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              opener?.focus({ preventScroll: true });
            }}
          />
        </Suspense>
      </Show>
    </div>
  );
}
