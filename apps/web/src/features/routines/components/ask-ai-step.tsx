import { t } from '@app/lib/i18n';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import SquareHalfIcon from '@icon/system/regular/square-half.svg';
import { Button, ButtonGroup, Card } from '@ui';
import { Match, Show, Switch } from 'solid-js';

/** The tools an Ask AI step used and what they changed, in a line. */
function activityLine(
  toolCalls?: number,
  changes?: number
): string | undefined {
  if (toolCalls === undefined) return undefined;
  const parts = [t('routineRuns.toolCalls', { count: toolCalls })];
  if (changes !== undefined && toolCalls > 0)
    parts.push(t('routineRuns.changes', { count: changes }));
  return parts.join(' · ');
}

/**
 * What an Ask AI step did: its reply and the tools it used, with its
 * conversation a click away. Runs recorded before replies were kept point to
 * the conversation instead.
 */
export function AskAiStep(props: {
  error?: string;
  /** Its final reply, clipped where it was recorded. */
  reply?: string;
  toolCalls?: number;
  changes?: number;
  /** Opens the step's conversation; absent when the run has none. */
  onOpenConversation?: () => void;
  /** Opens it in a new split, where there are splits. */
  onOpenConversationInSplit?: () => void;
}) {
  const activity = () => activityLine(props.toolCalls, props.changes);
  return (
    <Card variant="raised">
      <Card.Body>
        <Switch
          fallback={<p class="text-ink-muted">{t('routineRuns.askAiBody')}</p>}
        >
          <Match when={props.error}>
            {(error) => <p class="select-text text-failure">{error()}</p>}
          </Match>
          <Match when={props.reply}>
            {(reply) => (
              <p class="line-clamp-3 select-text whitespace-pre-line break-words text-ink">
                {reply()}
              </p>
            )}
          </Match>
        </Switch>
      </Card.Body>
      <Show when={activity() || props.onOpenConversation}>
        <Card.Footer>
          <span class="text-xs text-ink-muted">{activity()}</span>
          <Show when={props.onOpenConversation}>
            {(open) => (
              <Show
                when={props.onOpenConversationInSplit}
                fallback={
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => open()()}
                  >
                    {t('routineRuns.openConversation')}
                    <ArrowUpRightIcon class="size-3.5" />
                  </Button>
                }
              >
                {(openInSplit) => (
                  <ButtonGroup size="sm">
                    <ButtonGroup.Button onClick={() => open()()}>
                      {t('routineRuns.openConversation')}
                      <ArrowUpRightIcon class="size-3.5" />
                    </ButtonGroup.Button>
                    <ButtonGroup.Divider />
                    <ButtonGroup.Button
                      size="icon-sm"
                      aria-label={t('nav.openInNewSplit')}
                      tooltip={t('nav.openInNewSplit')}
                      onClick={() => openInSplit()()}
                    >
                      <SquareHalfIcon class="size-4" />
                    </ButtonGroup.Button>
                  </ButtonGroup>
                )}
              </Show>
            )}
          </Show>
        </Card.Footer>
      </Show>
    </Card>
  );
}
