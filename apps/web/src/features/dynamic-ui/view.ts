/**
 * The dynamic-UI view, as `crates/dynamic_ui` defines it. The server decodes
 * every view before the browser sees it, so the renderer takes the view as it
 * is serialized. Run `just gen-dynamic-ui-types` after changing a widget.
 */

import type {
  AgendaEvent_Serialize,
  CardItemType,
  EntityRef,
  Query_Serialize,
  TagNode_Serialize,
  View_Serialize,
  Widget_Serialize,
} from './generated/types';
import type { ChartWidget, GenerativeWidget } from './spec';

export type { CardItemType, EntityRef };
export type AgendaEvent = AgendaEvent_Serialize;
export type TagNode = TagNode_Serialize;
export type Query = Query_Serialize;
/**
 * A widget the renderer draws: the generated union, with the chart and the
 * generative-UI widgets as `spec.ts` has them until the server exports them.
 */
export type Widget =
  | Exclude<Widget_Serialize, { type: 'chart' }>
  | ChartWidget
  | GenerativeWidget;
export type View = Omit<View_Serialize, 'widgets'> & { widgets: Widget[] };

export type WidgetType = Widget['type'];

/** Narrow a `Widget` to a specific variant by its `type`. */
export type WidgetOf<T extends WidgetType> = Extract<Widget, { type: T }>;
