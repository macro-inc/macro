import type { CardPosition } from '@service-storage/generated/schemas/cardPosition';
import type { ResultAsync } from 'neverthrow';
import type { Accessor } from 'solid-js';
import type { CardMove } from '../database/core/board-moves';
import type { CardMoved } from '../database/core/view-state';
import type { DatabaseOpFailure } from '../database/core/write-failure';
import type { BoardPositionsState } from '../database/primitives/board-layout';

/** Where a board's card places come from, and how a move is written. */
export type BoardPositions = {
  /** Stable view identity; switching it retires pending visual moves and sort prompts. */
  viewId?: string;
  state: Accessor<BoardPositionsState>;
  /** Reading this capability binds it to the current view for a pending move. */
  setPositions?: (
    change: (positions: CardPosition[]) => CardPosition[]
  ) => void;
  move?: (move: CardMove) => ResultAsync<CardMoved, DatabaseOpFailure>;
};
