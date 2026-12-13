// The members of the Property namespace (see property.ts).

export { Layout } from './core/Layout';
export { Root } from './core/Root';
export { Slot } from './core/Slot';
// Editors — auto-dispatch by valueType. Use Property.Editor for "do the
// right thing", or compose with InlineEditor / PopoverEditor when you need
// finer control over where the editor sits in the tree. The per-type editor
// leaves (InlineBoolean, InlineLink, InlineNumber, InlineText) are rare —
// prefer the dispatchers.
export {
  InlineBooleanEditor as InlineBoolean,
  InlineEditor,
  InlineLinkEditor as InlineLink,
  InlineNumberEditor as InlineNumber,
  InlineTextEditor as InlineText,
  PopoverEditor,
  PropertyEditor as Editor,
  // PopoverEditor for pills inside a touch sheet: entity pickers in a sheet.
  SheetEditor,
} from './editors';
export { EditorPopover } from './editors/popover/EditorPopover';
// PopoverEditor that also edits text, number, link and checkbox values, for
// chips that show those types.
export { ValuePopoverEditor } from './editors/popover/ValuePopoverEditor';
// Display extractors take property as a prop and render no behavior;
// behavior extractors (Caret, EditTrigger, Pill) read from <Property.Root>
// context.
export {
  PropertyCaret as Caret,
  PropertyChips as Chips,
  PropertyEditTrigger as EditTrigger,
  PropertyEmpty as Empty,
  PropertyIcon as Icon,
  PropertyLabel as Label,
  PropertyPill as Pill,
  PropertyText as Text,
  PropertyTooltip as Tooltip,
  PropertyUserStack as UserStack,
} from './extractors';
