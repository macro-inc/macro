import { MarkdownTranslationAction } from '@app/features/message-translation/message-translation';
import { ActionMenu } from './ActionMenu';
import { AgentBadge } from './AgentBadge';
import { AgentSessionLink } from './AgentSessionLink';
import { Attachments } from './Attachments';
import { Content } from './Content';
import { DateDivider } from './DateDivider';
import { EditedIndicator } from './EditedIndicator';
import { FromPill } from './FromPill';
import { HoverActions } from './HoverActions';
import { Layout } from './Layout';
import { MediaPreview } from './MediaPreview';
import { MessageFlag } from './MessageFlag';
import { NewDivider } from './NewDivider';
import { PinnedActions } from './PinnedActions';
import { Reactions } from './Reactions';
import { Root } from './Root';
import { SenderIcon } from './SenderIcon';
import { MessageSenderName } from './SenderName';
import { Slot } from './Slot';
import { Timestamp } from './Timestamp';

export const Message = {
  Root,
  Layout,
  Slot,
  SenderName: MessageSenderName,
  AgentBadge,
  AgentSessionLink,
  FromPill,
  SenderIcon,
  Timestamp,
  Translation: MarkdownTranslationAction,
  Content,
  Attachments,
  DateDivider,
  NewDivider,
  Reactions,
  EditedIndicator,
  HoverActions,
  MessageFlag,
  ActionMenu,
  PinnedActions,
  MediaPreview,
};
