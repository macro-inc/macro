import { t } from '@app/lib/i18n';
import { DeleteDialog } from '@ui/components/DeleteDialog';
import { isTrackedPipeline, type Pipeline } from '../core/pipeline';

/** Confirms moving a pipeline and its entries to Trash. */
export function PipelineTrashDialog(props: {
  pipeline: Pipeline;
  open: boolean;
  pending: boolean;
  onOpenChange(open: boolean): void;
  onCloseAutoFocus?(event: Event): void;
  onTrash(): void;
}) {
  return (
    <DeleteDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      onCloseAutoFocus={props.onCloseAutoFocus}
      pending={props.pending}
      title={t('crm.pipelineTrashTitle')}
      body={
        <p>
          {isTrackedPipeline(props.pipeline)
            ? t('crm.pipelineTrashBodyTracked')
            : t('crm.pipelineTrashBody')}
        </p>
      }
      deleteLabel={t('crm.pipelineTrashConfirm')}
      cancelLabel={t('common.cancel')}
      onDelete={props.onTrash}
    />
  );
}
