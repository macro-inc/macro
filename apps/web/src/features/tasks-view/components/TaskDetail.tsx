import {
  MarkdownDetail,
  MarkdownDetailBodyState,
  type MarkdownDetailContext,
} from '@app/features/drive-view/views/MarkdownDetail';
import { t } from '@app/lib/i18n';
import type { JSX } from 'solid-js';
import type { TaskDetailTarget } from '../types';

export type TaskDetailContext = MarkdownDetailContext;

export type TaskDetailProps = {
  task: TaskDetailTarget;
  onDuplicate?: (id: string, name: string) => void;
  onDelete?: () => void;
  children?: (context: TaskDetailContext) => JSX.Element;
};

export function TaskDetailBodyState(props: {
  error?: unknown;
  actionLabel?: string;
  onAction?: () => void;
}) {
  return <MarkdownDetailBodyState kind="task" {...props} />;
}

/** Renders one task document without owning view navigation or breadcrumbs. */
export function TaskDetail(props: TaskDetailProps) {
  return (
    <MarkdownDetail
      documentId={props.task.id}
      kind="task"
      fallbackName={props.task.fallbackName ?? t('tasksView.newTaskName')}
      onDuplicate={props.onDuplicate}
      onDelete={props.onDelete}
      children={props.children}
    />
  );
}
