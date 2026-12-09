import type { TemplateDate } from '@service-storage/generated/schemas/templateDate';
import type { TemplateDates } from '@service-storage/generated/schemas/templateDates';
import { batch } from 'solid-js';
import { createStore, unwrap } from 'solid-js/store';
import {
  fixedTemplateDate,
  type ResolvedTemplateDates,
  resolveTemplateDates,
  type TemplateDateSnapshot,
} from '../core/dates';

export type TemplateDateField = 'start' | 'due';
export type { TemplateDateSnapshot } from '../core/dates';

/** Shared calendar rules for template editors and their live creation drafts. */
export function createTemplateDateDefaults(options: {
  read(): ResolvedTemplateDates;
  write(field: TemplateDateField, date: Date | null): void;
  timeZone(): string;
  initial?: TemplateDateSnapshot;
  anchor?(): Date;
  dueFromApplyDate?: boolean;
}) {
  const [state, setState] = createStore<TemplateDateSnapshot>({
    dates: options.initial?.dates,
    appliedAt: options.initial?.appliedAt ?? new Date().toISOString(),
  });
  const dates = () => state.dates && unwrap(state.dates);
  const snapshot = (): TemplateDateSnapshot => structuredClone(unwrap(state));
  const anchor = () => options.anchor?.() ?? new Date(state.appliedAt);
  const apply = (
    rules: TemplateDates | undefined,
    appliedAt = new Date().toISOString()
  ) => {
    batch(() => {
      setState({ dates: rules && structuredClone(rules), appliedAt });
      if (!rules) return;
      const next = resolveTemplateDates(
        rules,
        anchor(),
        options.timeZone(),
        undefined,
        options.dueFromApplyDate
      );
      options.write('start', next.start);
      options.write('due', next.due);
    });
  };
  const restore = (value: TemplateDateSnapshot | undefined) =>
    setState({
      dates: value?.dates && structuredClone(value.dates),
      appliedAt: value?.appliedAt ?? new Date().toISOString(),
    });
  const setRule = (field: TemplateDateField, rule: TemplateDate | null) => {
    const current = dates() ?? {
      start: fixedTemplateDate(options.read().start, options.timeZone()),
      due: fixedTemplateDate(options.read().due, options.timeZone()),
    };
    const next = { ...current, [field]: rule };
    const resolved = resolveTemplateDates(
      next,
      anchor(),
      options.timeZone(),
      undefined,
      options.dueFromApplyDate
    );
    batch(() => {
      setState({ dates: next });
      options.write(field, resolved[field]);
      if (field === 'start' && next.due?.type === 'relative')
        options.write('due', resolved.due);
    });
  };
  const setAbsolute = (field: TemplateDateField, value: Date | null) => {
    if (!dates()) {
      options.write(field, value);
      return;
    }
    // A direct draft edit detaches only that field; the saved template remains immutable.
    setRule(field, fixedTemplateDate(value, options.timeZone()));
  };
  const beginNew = () => {
    if (dates()) return;
    const current = options.read();
    apply({
      start: current.start
        ? fixedTemplateDate(current.start, options.timeZone())
        : { type: 'relative', days: 0 },
      due: fixedTemplateDate(current.due, options.timeZone()),
    });
  };
  return {
    dates,
    snapshot,
    apply,
    restore,
    setRule,
    setAbsolute,
    beginNew,
    anchor,
    resolved: options.read,
    dueFromApplyDate: options.dueFromApplyDate ?? false,
  };
}

export type TemplateDateDefaults = ReturnType<
  typeof createTemplateDateDefaults
>;
