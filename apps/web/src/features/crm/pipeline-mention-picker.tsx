import { useUserInfo } from '@core/context/user';
import type { IUser } from '@core/user';
import { Show } from 'solid-js';
import { DatabaseMentionPicker } from '../block-database/database-mentions';
import type { DatabaseMentionPickerProps } from '../database/components/grid-cell';
import { includeCurrentUser } from './core/pipeline';

/**
 * A pipeline cell's mention picker. People cells always offer the signed-in
 * user, who then leads the list before anything is typed, as in task
 * Assignees; other cells keep the database picker as it is.
 */
export function PipelineMentionPicker(props: DatabaseMentionPickerProps) {
  const userInfo = useUserInfo();
  const viewer = (): IUser | undefined => {
    const info = userInfo();
    if (!info?.id) return undefined;
    return {
      id: info.id,
      email: info.email ?? '',
      name: info.name || info.email || '',
    };
  };
  const transformUsers = (users: readonly IUser[]) =>
    includeCurrentUser(users, viewer());
  return (
    <Show
      when={props.specificEntityType === 'USER'}
      fallback={<DatabaseMentionPicker {...props} />}
    >
      <DatabaseMentionPicker {...props} transformUsers={transformUsers} />
    </Show>
  );
}
