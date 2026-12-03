import { t } from '@app/lib/i18n';
import ArrowsClockwiseIcon from '@icon/system/regular/arrows-clockwise.svg';
import { Button, Card } from '@ui';

/**
 * A newer version of the template the routine was made from, offered to its
 * owner above the routine's page: review it as an update, or ignore it.
 */
export function TemplateUpdateNotice(props: {
  templateName: string;
  onReview(): void;
  onIgnore(): void;
}) {
  const heading = () =>
    t('routineTemplates.updateAvailable', { name: props.templateName });
  return (
    <section aria-label={heading()}>
      <Card variant="raised">
        <Card.Body class="flex min-w-0 items-start gap-3 @max-[600px]/routine:flex-wrap">
          <ArrowsClockwiseIcon class="mt-0.5 size-4 shrink-0 text-accent" />
          <div class="grid min-w-0 flex-1 gap-1 @max-[600px]/routine:basis-[calc(100%-1.75rem)]">
            <span class="text-sm font-medium text-ink">{heading()}</span>
            <span class="text-sm text-ink-muted">
              {t('routineTemplates.updateAvailableDetail')}
            </span>
          </div>
          <div class="flex shrink-0 items-center gap-2 @max-[600px]/routine:ml-7">
            <Button variant="ghost" size="sm" onClick={() => props.onIgnore()}>
              {t('routineTemplates.ignoreUpdate')}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => props.onReview()}
            >
              {t('routineTemplates.reviewUpdate')}
            </Button>
          </div>
        </Card.Body>
      </Card>
    </section>
  );
}
