import type { Accessor, Component } from 'solid-js';
import type { EntityAppearance } from '../../entity-appearance/core/appearance';
import type { RoutineApp } from '../core/draft';
import type {
  AddedStep,
  CodeStepDraft,
  RoutineSoFar,
  StepKind,
} from '../core/routine-steps';
import type { RoutineTarget } from '../core/routine-target';
import type { RoutineTriggerDraft } from '../core/routine-triggers';
import type { HistoryMetadata } from './history';

export type RoutineEditorSlots = {
  PromptEditor: Component<{
    initialValue: string;
    disabled?: boolean;
    onChange(value: string): void;
  }>;
  ExecutionPicker: Component<{
    target: RoutineTarget;
    onChange(target: RoutineTarget): void;
  }>;
  Triggers: Component<{
    triggers: RoutineTriggerDraft[];
    onChange(triggers: RoutineTriggerDraft[]): void;
    /** `rows` for the routine page's When card; inline tokens otherwise. */
    layout?: 'rows' | 'add';
    /** Triggers, by id, missing a value they need before creating. */
    missing?: readonly string[];
  }>;
  Apps: Component<{
    apps: RoutineApp[];
    onChange(apps: RoutineApp[]): void;
    /** A chip listing the apps (default), or an "Add connection" button. */
    variant?: 'chip' | 'button';
  }>;
  /** Connects an app the routine requires that the viewer hasn't. */
  ConnectApp: Component<{ app: RoutineApp }>;
  /** The viewer's connected app slugs; undefined until they load. */
  createConnectedApps(): Accessor<ReadonlySet<string> | undefined>;
  /** AI that adds and changes steps; without it, steps are added by hand. */
  createStepAuthor?(routine: Accessor<RoutineSoFar>): StepAuthor;
  /**
   * Opens the icon picker for a sub-routine, returning what closes it;
   * without it its icon stays.
   */
  changeSubRoutineIcon?(request: SubRoutineIconRequest): SubRoutineIconPicker;
};

/** An open sub-routine icon picker. */
export type SubRoutineIconPicker = { close(): void };

/** A sub-routine's icon to change, and where its picker opens. */
export type SubRoutineIconRequest = {
  appearance: EntityAppearance | null;
  name: string;
  anchor?: HTMLElement;
  onChange(appearance: EntityAppearance): void;
};

/** AI that writes one step at a time for a routine being edited. */
export type StepAuthor = {
  /** Whether it may write code steps; otherwise only Ask AI. */
  code(): boolean;
  /** Draft a step to add at the end; `kind` overrides AI's choice. */
  add(description: string, kind?: StepKind): Promise<AddedStep | string>;
  /** Rewrite a code step as `instruction` says, checked like a save. */
  revise(
    step: CodeStepDraft,
    instruction: string
  ): Promise<CodeStepDraft | string>;
};
export type RoutineDetailSlots = RoutineEditorSlots & {
  createChatMetadata(id: string): Accessor<HistoryMetadata>;
  createAgentMetadata(id: string): Accessor<HistoryMetadata>;
};
