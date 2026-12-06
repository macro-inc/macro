import { t } from '@app/lib/i18n';
import { Badge } from '@ui';

/** Marks a beta email provider (Outlook, IMAP / SMTP) wherever it is offered or listed. */
export function BetaBadge() {
  return (
    <Badge variant="outline" size="xs">
      {t('emailConnect.beta')}
    </Badge>
  );
}
