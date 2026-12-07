import { t } from '@app/lib/i18n';
import type { ComputerOffer } from '@service-auth/computers';
import { Button, Card } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { type JSX, Match, Show, Switch } from 'solid-js';
import type { AgentFace } from '../core/character';
import { AgentFaceAvatar } from './agent-face-avatar';

/** The computer the agent gets, and what the Confirm step knows of it. */
export type ConfirmComputer =
  | { kind: 'loading' }
  | { kind: 'failed'; retry: () => void }
  | {
      kind: 'ready';
      offer: Pick<ComputerOffer, 'vcpus' | 'memoryGb' | 'diskGb'>;
    }
  | { kind: 'none' };

/**
 * The Confirm step: who is being added, its one computer, and what it
 * costs as it works. `notice` is what Add last answered.
 */
export function ConfirmStep(props: {
  name: string;
  face: AgentFace;
  role: string;
  /** The letter the agent's avatar draws. */
  initial: string;
  computer: ConfirmComputer;
  notice?: JSX.Element;
}) {
  return (
    <div class="flex flex-col gap-3">
      <Card variant="raised">
        <Card.Body class="flex items-center gap-3">
          <span class="size-10 shrink-0">
            <AgentFaceAvatar face={props.face} initial={props.initial} />
          </span>
          <div class="flex min-w-0 flex-col">
            <div class="text-base font-medium text-ink wrap-anywhere">
              {props.name.trim()}
            </div>
            <Show when={props.role.trim()}>
              {(role) => (
                <div class="line-clamp-2 text-sm text-ink-muted wrap-anywhere">
                  {role()}
                </div>
              )}
            </Show>
          </div>
        </Card.Body>
      </Card>

      <section class="flex flex-col gap-1">
        <h3 class="text-sm font-medium text-ink">
          {t('agentCreator.computer')}
        </h3>
        <Switch>
          <Match when={props.computer.kind === 'loading'}>
            <Skeleton.Root label={t('common.loading')}>
              <Skeleton.Box radius="full" class="h-4 w-48" />
            </Skeleton.Root>
          </Match>
          <Match
            when={props.computer.kind === 'failed' ? props.computer : undefined}
          >
            {(failed) => (
              <div
                role="alert"
                class="flex flex-wrap items-center gap-2 text-sm text-ink-muted"
              >
                <span>{t('agentCreator.computerFailed')}</span>
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  onClick={() => failed().retry()}
                >
                  {t('agentCreator.tryAgain')}
                </Button>
              </div>
            )}
          </Match>
          <Match
            when={props.computer.kind === 'ready' ? props.computer : undefined}
          >
            {(ready) => (
              <p class="text-sm text-ink-muted">
                {t('agentCreator.computerSpecs', {
                  vcpus: ready().offer.vcpus,
                  memory: ready().offer.memoryGb,
                  disk: ready().offer.diskGb,
                })}
                {' · '}
                {t('agentCreator.computerOnlyIt', { name: props.name.trim() })}
              </p>
            )}
          </Match>
          <Match when={props.computer.kind === 'none'}>
            <p class="text-sm text-ink-muted">{t('agentCreator.noComputer')}</p>
          </Match>
        </Switch>
      </section>

      <Card variant="raised">
        <Card.Body class="flex flex-col gap-2 text-sm">
          <div class="flex items-baseline justify-between gap-3">
            <span class="text-ink">{t('agentCreator.modelUsage')}</span>
            <span class="text-right text-ink">
              {t('agentCreator.modelUsagePrice')}
            </span>
          </div>
          <p class="text-xs text-ink-muted">
            {t('agentCreator.payAsItWorksDetail')}
          </p>
        </Card.Body>
      </Card>

      <Show when={props.notice}>{props.notice}</Show>

      <p class="text-xs text-ink-muted">{t('agentCreator.worksOnItsOwn')}</p>
    </div>
  );
}
