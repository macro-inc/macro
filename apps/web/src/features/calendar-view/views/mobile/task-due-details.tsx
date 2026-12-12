import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import {
  TaskDueDetailsBody,
  type TaskDueDetailsProps,
} from '../shared/task-due-details-body';

export function TaskDueDetailsSheet(props: TaskDueDetailsProps) {
  const anchor = props.selection.anchor;
  const fallback = props.selection.returnFocus;
  return (
    <MobileDrawer
      side="bottom"
      open
      restoreFocus
      onFinalFocus={(event) => {
        event.preventDefault();
        const target = anchor?.isConnected ? anchor : fallback;
        if (target?.isConnected) {
          if (!target.hasAttribute('tabindex')) target.tabIndex = -1;
          target.focus({ preventScroll: true });
        }
      }}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      preventScroll={false}
      preventScrollbarShift={false}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label={props.task.title}
          class="overflow-hidden"
        >
          <MobileDrawer.Handle class="pb-1" />
          <MobileDrawer.ScrollBody class="px-4 pb-6">
            <TaskDueDetailsBody {...props} />
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
