/** Presentation-only picker item, independent of the template entity. */
export type TemplatePickerItem = {
  key: string;
  label: string;
  shared: boolean;
  select(): void;
  edit?: () => void;
};
