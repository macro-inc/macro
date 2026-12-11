import { t } from '@app/lib/i18n';
import { ShareStatusBadge } from '@core/component/TopBar/ShareStatusBadge';

/**
 * Who sees a record, beside its name: Just me for a private record (a person
 * under a private company too), otherwise Team. A missing answer is Team.
 */
export function RecordVisibilityBadge(props: {
  private: boolean;
  archived: boolean;
}) {
  const tooltip = () => {
    if (props.private) return t('crmRecord.privateToYou');
    return t(
      props.archived ? 'crmRecord.sharedWithAdmins' : 'crmRecord.sharedWithTeam'
    );
  };
  return (
    <ShareStatusBadge
      label={t(
        props.private
          ? 'crmRecord.privateVisibility'
          : 'crmRecord.teamVisibility'
      )}
      tooltip={tooltip()}
      private={props.private}
    />
  );
}
