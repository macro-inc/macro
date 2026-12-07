/** One `<option>` child, as a value and label. */
export type ChildOption = {
  kind: 'option';
  value: string;
  label: string;
  disabled: boolean;
};

export type ChildEntry =
  | ChildOption
  | { kind: 'separator' }
  | { kind: 'group'; label: string; options: ChildOption[] };

/** The `<option>`, `<optgroup>` and `<hr>` children a page wrote. */
export function readOptions(nodes: Node[]): ChildEntry[] {
  return nodes.flatMap((node): ChildEntry[] => {
    if (node instanceof HTMLOptionElement) return [option(node)];
    if (node instanceof HTMLHRElement) return [{ kind: 'separator' }];
    if (node instanceof HTMLOptGroupElement)
      return [
        {
          kind: 'group',
          label: node.label,
          options: [...node.querySelectorAll('option')].map(option),
        },
      ];
    return [];
  });
}

function option(element: HTMLOptionElement): ChildOption {
  return {
    kind: 'option',
    value: element.value,
    label: element.label || element.text,
    disabled: element.disabled,
  };
}

/** A run of options a menu shows together: an `<optgroup>`, or the options
 * between two `<hr>`s. */
export type OptionSection = { label?: string; options: ChildOption[] };

export function optionSections(entries: ChildEntry[]): OptionSection[] {
  const sections: OptionSection[] = [];
  let open: OptionSection | null = null;
  for (const entry of entries) {
    if (entry.kind === 'option') {
      if (!open) {
        open = { options: [] };
        sections.push(open);
      }
      open.options.push(entry);
      continue;
    }
    open = null;
    if (entry.kind === 'group')
      sections.push({ label: entry.label, options: entry.options });
  }
  return sections.filter((section) => section.options.length > 0);
}
