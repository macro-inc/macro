import { SidePanel } from '@components/app/side-panel';
import type { ParentProps } from 'solid-js';

/**
 * A company's or person's page and its floating details panel, which opens
 * beside the record where the pane has room and stays closed elsewhere.
 */
export function RecordLayout(props: ParentProps<{ headerToggle?: boolean }>) {
  return (
    <SidePanel.Layout
      headerToggle={props.headerToggle}
      floating
      besideWhenWide
      defaultOpen={false}
    >
      {props.children}
    </SidePanel.Layout>
  );
}
