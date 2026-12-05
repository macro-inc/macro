import Presentation from '@icon/system/regular/presentation.svg';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import { Tabs } from '@ui';

/** A canvas shown as a deck of its slides, or as the whole board. */
export type CanvasMode = 'slides' | 'canvas';

/** The Slides and Canvas switch both views show. */
export function CanvasModeTabs(props: {
  mode: CanvasMode;
  onMode: (mode: CanvasMode) => void;
}) {
  return (
    <Tabs
      aria-label="View"
      size="sm"
      options={[
        { value: 'slides', label: 'Slides', icon: Presentation },
        { value: 'canvas', label: 'Canvas', icon: SquaresFour },
      ]}
      value={props.mode}
      onChange={props.onMode}
    />
  );
}
