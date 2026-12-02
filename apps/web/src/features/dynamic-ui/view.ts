/**
 * The dynamic-UI view, as `crates/dynamic_ui` defines it. The server decodes
 * every view before the browser sees it, so the renderer takes the view as it
 * is serialized. Run `just gen-dynamic-ui-types` after changing a widget.
 */

import type {
  AgendaEvent_Serialize,
  CalloutTone,
  CardItemType,
  ChartKind,
  ChoiceOption_Serialize,
  ComparisonOption_Serialize,
  EntityRef,
  NumberFormat_Serialize,
  Query_Serialize,
  StatDelta_Serialize,
  StatItem_Serialize,
  Step_Serialize,
  StepStatus,
  TableColumn_Serialize,
  TagNode_Serialize,
  View_Serialize,
  Widget_Serialize,
} from './generated/types';

export type { CalloutTone, CardItemType, ChartKind, EntityRef, StepStatus };
export type NumberFormat = NumberFormat_Serialize;
export type StatItem = StatItem_Serialize;
export type StatDelta = StatDelta_Serialize;
export type ComparisonOption = ComparisonOption_Serialize;
export type ChoiceOption = ChoiceOption_Serialize;
export type StepItem = Step_Serialize;
export type TableColumn = TableColumn_Serialize;
export type AgendaEvent = AgendaEvent_Serialize;
export type TagNode = TagNode_Serialize;
export type Query = Query_Serialize;
export type View = View_Serialize;
export type Widget = Widget_Serialize;

export type WidgetType = Widget['type'];

/** Narrow a `Widget` to a specific variant by its `type`. */
export type WidgetOf<T extends WidgetType> = Extract<Widget, { type: T }>;
