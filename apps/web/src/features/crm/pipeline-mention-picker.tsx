import { useUserInfo } from '@core/context/user';
import type { IUser } from '@core/user';
import { isRealNamePart, useOwnUserName } from '@queries/auth/user-name-self';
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
  return (
    <Show
      when={props.specificEntityType === 'USER'}
      fallback={<DatabaseMentionPicker {...props} />}
    >
      <PeopleMentionPicker {...props} />
    </Show>
  );
}

/** Names the signed-in user as the sidebar does: their name, else address. */
function PeopleMentionPicker(props: DatabaseMentionPickerProps) {
  const userInfo = useUserInfo();
  const ownName = useOwnUserName();
  const viewer = (): IUser | undefined => {
    const info = userInfo();
    if (!info?.id) return undefined;
    const email = info.email ?? '';
    const name = ownName();
    const fullName = [name?.first_name, name?.last_name]
      .map((part) => part?.trim())
      .filter((part): part is string => isRealNamePart(part))
      .join(' ');
    return { id: info.id, email, name: fullName || email };
  };
  const transformUsers = (users: readonly IUser[]) =>
    includeCurrentUser(users, viewer());
  return <DatabaseMentionPicker {...props} transformUsers={transformUsers} />;
}
