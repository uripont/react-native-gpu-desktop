// Keys for the whole app, such as its shortcuts, wherever the focus is:
//
//   import { addKeyListener } from 'react-native-gpu-desktop/keyboard';
//
// Any component also has React Native's `onKeyDown` and `onKeyUp`, which get
// the keys pressed while it, or a component inside it, has the focus. Those
// run first, and `event.stopPropagation()` keeps a key from the listeners.
// `event.preventDefault()` keeps the host from what the key does by itself:
// moving the focus, pressing, scrolling, closing a modal or typing.
import type { NativeSyntheticEvent } from 'react-native';

/** The fields of the web's KeyboardEvent. */
export type KeyEvent = NativeSyntheticEvent<{
  /** What the key means, with the modifiers applied: 'a', 'A', 'Enter', 'ArrowLeft'. */
  key: string;
  /** Where it is on the keyboard, whatever its layout: 'KeyA'. */
  code: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  /** Whether the key is held down. */
  repeat: boolean;
}>;

// React Native has these in its Flow types, but not in its TypeScript ones.
declare module 'react-native' {
  interface ViewProps {
    onKeyDown?: ((event: KeyEvent) => void) | undefined;
    onKeyDownCapture?: ((event: KeyEvent) => void) | undefined;
    onKeyUp?: ((event: KeyEvent) => void) | undefined;
    onKeyUpCapture?: ((event: KeyEvent) => void) | undefined;
  }
}

type Listener = (event: KeyEvent) => void;

const listeners = { keyDown: new Set<Listener>(), keyUp: new Set<Listener>() };

/** Calls the listener with every key pressed or released. */
export function addKeyListener(type: 'keyDown' | 'keyUp', listener: Listener) {
  // Its own function, so that adding one twice takes removing it twice.
  const call: Listener = (event) => listener(event);
  listeners[type].add(call);
  return { remove: () => void listeners[type].delete(call) };
}

/** For the component every root is wrapped in (overrides/AppContainer.js). */
export const rootKeyHandlers = {
  onKeyDown: (event: KeyEvent) => [...listeners.keyDown].forEach((call) => call(event)),
  onKeyUp: (event: KeyEvent) => [...listeners.keyUp].forEach((call) => call(event)),
};
