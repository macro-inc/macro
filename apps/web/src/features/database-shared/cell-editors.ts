import type { CellTextEditorProps } from '../../components/cell-text-editor/types';
import type {
  DatabaseEntityType,
  DatabaseMention,
} from '../database/core/column-inference';

/** What a host's mention or project picker gets from the cell it edits. */
export type DatabaseMentionPickerProps = {
  anchor?: HTMLElement;
  specificEntityType?: DatabaseEntityType;
  value: string | null;
  search: string;
  onSearchChange?: (search: string) => void;
  onSelect: (mention: DatabaseMention, direction?: 1 | -1) => void;
  onClose: (restoreFocus?: boolean) => void;
  /** Tab or Shift+Tab out of the picker without choosing, keeping the value. */
  onLeave?: (direction: 1 | -1) => void;
  /** Where the picker mounts in place of the page body. */
  mount?: HTMLElement;
};

export type DatabaseTextEditorProps = CellTextEditorProps & {
  inferType?: boolean;
  onInferMention?: (mention: DatabaseMention) => void;
};
