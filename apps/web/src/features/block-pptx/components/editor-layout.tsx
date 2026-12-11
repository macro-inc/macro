/**
 * How the editor's regions are arranged. The editor builds its regions (the
 * ribbon, the slide rail or filmstrip, the stage, the right-side panes,
 * notes and the status bar) and a layout places them: the desktop layout
 * here, PowerPoint's arrangement, or the phone's (`views/mobile`), chosen
 * by the block's entry.
 */

import type { RibbonTab } from '@core/component/OfficeRibbon/ribbon';
import { type Component, createContext, type JSX } from 'solid-js';
import type { RibbonEnv } from './ribbon/ribbon';

export interface EditorLayoutProps {
  env: RibbonEnv;
  /** The ribbon's tabs, for a layout that shows them elsewhere. */
  tabs: RibbonTab[];
  readonly: boolean;
  /** Whether the person may edit the deck at all. */
  canEdit: boolean;
  /** Viewing only, until Edit (the phone opens decks this way). */
  viewing: boolean;
  onViewing: (viewing: boolean) => void;
  /** The slide sorter replaces the stage. */
  sorterActive: boolean;
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
  /** The ribbon tab shown, and its switch (for a layout without the ribbon). */
  activeTab: string;
  onTabChange: (id: string) => void;
  /** Slide Master view: the rail lists masters and layouts. */
  masterActive: boolean;
  /** Text is being edited: commands must not take focus from it. */
  keepFocus: boolean;
  /** New slide (a new layout in Slide Master view), as Ctrl+M. */
  onNewSlide: () => void;
  saveLabel: string;
  saveFailed: boolean;
  onSave: () => void;
  onPrint: () => void;
  onExport: () => void;
  onDownload: () => void;
  ribbon: JSX.Element;
  /** The slide rail (or the master rail in Slide Master view). */
  rail: JSX.Element;
  /** The slides as one scrolling row. */
  strip: JSX.Element;
  /** The slide sorter, when it is on. */
  sorter: JSX.Element;
  stage: JSX.Element;
  /** The right-side pane, when one is open. */
  panes: JSX.Element;
  /** A chart's data editor, when one is open (both layouts show it). */
  dataPanel: JSX.Element;
  notes: JSX.Element;
  status: JSX.Element;
}

/** PowerPoint's arrangement: ribbon, rail, stage with its pane, notes, status bar. */
export function DesktopEditorLayout(props: EditorLayoutProps) {
  return (
    <>
      {props.ribbon}
      <div class="flex min-h-0 flex-1">
        {props.rail}
        <div class="flex min-w-0 flex-1 flex-col">
          {props.sorter}
          <div
            class="relative flex min-h-0 flex-1"
            classList={{ hidden: props.sorterActive }}
          >
            {props.stage}
            {props.panes}
          </div>
          {props.dataPanel}
          {props.notes}
          {props.status}
        </div>
      </div>
    </>
  );
}

/** A layout, and whether a deck opens in it to view (Edit turns editing on). */
export type EditorLayout = Component<EditorLayoutProps> & {
  opensToView?: boolean;
};

export const EditorLayoutContext =
  createContext<EditorLayout>(DesktopEditorLayout);
