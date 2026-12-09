import { type Accessor, createContext, useContext } from 'solid-js';

export type OptionHeaderAction = { select: () => void };

export type OptionHeaderActionContextValue = {
  register: (action: OptionHeaderAction) => () => void;
  isSelected: Accessor<boolean>;
  onMouseEnter: () => void;
};

export const OptionHeaderActionContext =
  createContext<OptionHeaderActionContextValue>();

export const useOptionHeaderActionContext = () =>
  useContext(OptionHeaderActionContext);
