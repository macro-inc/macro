import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createFindBarController } from './createFindBarController';

function setup() {
  const composer = document.createElement('textarea');
  const field = document.createElement('input');
  document.body.append(composer, field);
  const fallbackFocus = vi.fn();
  let dispose = () => {};
  const controller = createRoot((d) => {
    dispose = d;
    return createFindBarController<string>(
      () => ({
        results: () => [],
        isFetching: () => false,
        navigate: () => {},
      }),
      { fallbackFocus }
    );
  });
  const openBar = () => {
    controller.open();
    controller.setInputEl(field);
    field.focus();
  };
  return { composer, field, fallbackFocus, controller, openBar, dispose };
}

afterEach(() => {
  document.body.replaceChildren();
});

describe('createFindBarController focus', () => {
  it('gives the focus back to where it was when the bar closes', () => {
    const { composer, controller, openBar, fallbackFocus, dispose } = setup();
    composer.focus();
    openBar();

    controller.close();

    expect(controller.isOpen()).toBe(false);
    expect(document.activeElement).toBe(composer);
    expect(fallbackFocus).not.toHaveBeenCalled();
    dispose();
  });

  it('gives the focus back when the open shortcut closes the bar', () => {
    const { composer, controller, openBar, dispose } = setup();
    composer.focus();
    openBar();

    controller.open();

    expect(controller.isOpen()).toBe(false);
    expect(document.activeElement).toBe(composer);
    dispose();
  });

  it('falls back when what had the focus is gone', () => {
    const { controller, openBar, fallbackFocus, dispose } = setup();
    const menuItem = document.createElement('button');
    document.body.append(menuItem);
    menuItem.focus();
    openBar();
    menuItem.remove();

    controller.close();

    expect(fallbackFocus).toHaveBeenCalledOnce();
    dispose();
  });

  it('falls back when nothing had the focus', () => {
    const { controller, openBar, fallbackFocus, dispose } = setup();
    openBar();

    controller.close();

    expect(fallbackFocus).toHaveBeenCalledOnce();
    dispose();
  });
});
