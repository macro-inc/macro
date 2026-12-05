import { t } from '@app/lib/i18n';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import SquareHalfIcon from '@icon/system/regular/square-half.svg';
import { Button, ButtonGroup, Card } from '@ui';
import { Show } from 'solid-js';

/**
 * What an Ask AI step did. Its reply and tool calls aren't recorded with the
 * run, so the card points to its conversation.
 */
export function AskAiStep(props: {
  error?: string;
  /** Opens the step's conversation; absent when the run has none. */
  onOpenConversation?: () => void;
  /** Opens it in a new split, where there are splits. */
  onOpenConversationInSplit?: () => void;
}) {
  return (
    <Card variant="raised">
      <Card.Body>
        <Show
          when={props.error}
          fallback={<p class="text-ink-muted">{t('routineRuns.askAiBody')}</p>}
        >
          {(error) => <p class="select-text text-failure">{error()}</p>}
        </Show>
      </Card.Body>
      <Show when={props.onOpenConversation}>
        {(open) => (
          <Card.Footer>
            <Show
              when={props.onOpenConversationInSplit}
              fallback={
                <Button variant="secondary" size="sm" onClick={() => open()()}>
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
          </Card.Footer>
        )}
      </Show>
    </Card>
  );
}
