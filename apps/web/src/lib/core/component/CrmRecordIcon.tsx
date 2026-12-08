import { EntityIcon, type EntityIconProps } from '@core/component/EntityIcon';
import { createGraphqlItemPreviewQuery } from '@queries/preview/graphql';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import { Show } from 'solid-js';

/** ID-only references join the normal authorized, batched entity preview. */
export function CrmRecordIcon(
  props: EntityIconProps & { recordId?: string | null }
) {
  return (
    <Show
      when={
        props.targetType === 'crm_company' &&
        crmAccessAllowed() &&
        props.recordId
      }
      fallback={<EntityIcon {...props} />}
    >
      {(id) => {
        const preview = createGraphqlItemPreviewQuery(
          () => ({ id: id(), type: 'crm_company' }),
          false
        );
        const iconUrl = () => {
          const record = preview.data();
          return record &&
            !record.loading &&
            record.access === 'access' &&
            record.type === 'crm_company'
            ? record.iconUrl
            : undefined;
        };
        const customLogoFileId = () => {
          const record = preview.data();
          return record &&
            !record.loading &&
            record.access === 'access' &&
            record.type === 'crm_company'
            ? record.customLogoFileId
            : undefined;
        };
        return (
          <EntityIcon
            {...props}
            iconUrl={iconUrl()}
            customLogoFileId={customLogoFileId()}
          />
        );
      }}
    </Show>
  );
}
