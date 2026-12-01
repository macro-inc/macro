/**
 * The generative-UI widgets as the design specifies them, until
 * `crates/dynamic_ui` exports them and `just gen-dynamic-ui-types` writes
 * them into `generated/types.ts`. Delete this file then and read the
 * generated types instead.
 */

import type { Widget_Serialize } from './generated/types';

/** How a number reads: a plain number, money, a share, or a count of a unit. */
export type NumberFormat = {
  style: 'number' | 'currency' | 'percent';
  /** ISO 4217 code, for `currency`. */
  currency?: string | null;
  /** Written after the number: "hrs", "tickets". */
  unit?: string | null;
  /** Digits after the point, 0-4. */
  decimals?: number | null;
};

type GeneratedChart = Extract<Widget_Serialize, { type: 'chart' }>;

export type ChartKind = 'bar' | 'line' | 'area' | 'donut';

export type ChartWidget = Omit<GeneratedChart, 'kind'> & {
  kind: ChartKind;
  subtitle?: string | null;
  /** Bars or areas of several series stack on each other. */
  stacked?: boolean | null;
  /** Bars run left to right, one row per label. */
  horizontal?: boolean | null;
  format?: NumberFormat | null;
  /** A target value, drawn as a reference line. */
  goal?: number | null;
  summary?: string | null;
};

export type TableColumn = {
  label: string;
  align?: 'start' | 'end' | null;
  format?: NumberFormat | null;
};

export type TableWidget = {
  type: 'table';
  title?: string | null;
  columns: TableColumn[];
  rows: (string | number | null)[][];
  caption?: string | null;
  summary?: string | null;
};

export type StatDelta = {
  value: number | null;
  format?: NumberFormat | null;
  /** Which way is good news; up when omitted. */
  better?: 'up' | 'down' | null;
};

export type StatItem = {
  label: string;
  value: number | string | null;
  format?: NumberFormat | null;
  delta?: StatDelta | null;
  caption?: string | null;
  trend?: (number | null)[] | null;
  /** How far along, 0 to 1. */
  progress?: number | null;
};

export type StatsWidget = {
  type: 'stats';
  title?: string | null;
  items: StatItem[];
  summary?: string | null;
};

export type ComparisonFact = { label: string; value: string };

export type ComparisonOption = {
  name: string;
  summary?: string | null;
  badge?: string | null;
  recommended?: boolean | null;
  facts?: ComparisonFact[] | null;
  pros?: string[] | null;
  cons?: string[] | null;
};

export type ComparisonWidget = {
  type: 'comparison';
  title?: string | null;
  options: ComparisonOption[];
  summary?: string | null;
};

export type ChoiceOption = {
  label: string;
  description?: string | null;
  /** Sent as the person's next message when they pick this option. */
  reply: string;
};

export type ChoicesWidget = {
  type: 'choices';
  prompt: string;
  options: ChoiceOption[];
  /** Offer a field for an answer of their own. */
  allowOther?: boolean | null;
  multiple?: boolean | null;
  summary?: string | null;
};

export type CalloutTone = 'info' | 'success' | 'warning' | 'danger' | 'tip';

export type CalloutWidget = {
  type: 'callout';
  tone: CalloutTone;
  title?: string | null;
  markdown: string;
  summary?: string | null;
};

export type StepStatus = 'done' | 'active' | 'todo' | 'blocked';

export type StepItem = {
  title: string;
  description?: string | null;
  status: StepStatus;
  owner?: string | null;
  due?: string | null;
};

export type StepsWidget = {
  type: 'steps';
  title?: string | null;
  items: StepItem[];
  summary?: string | null;
};

/** The widgets generative UI adds, which render only with its flag on. */
export type GenerativeWidget =
  | TableWidget
  | StatsWidget
  | ComparisonWidget
  | ChoicesWidget
  | CalloutWidget
  | StepsWidget;
