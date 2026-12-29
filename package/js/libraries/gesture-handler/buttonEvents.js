// react-native-gesture-handler/src/web/tools/ButtonEvents and
// GestureLifecycleEvents: how a handler tells the button it belongs to of a
// press. In a browser these are DOM events on the button's element.
export const ButtonEventName = {
  Press: 'onButtonPress',
  PressIn: 'onButtonPressIn',
  PressOut: 'onButtonPressOut',
  LongPress: 'onButtonLongPress',
  InteractionFinished: 'onButtonInteractionFinished',
};

export function dispatchButtonEvent(view, name, event) {
  view?.onButtonEvent?.(name, event);
}

// For a button whose look follows the browser's own events.
export const GestureLifecycleEvent = { Began: 'began', Canceled: 'canceled' };
export function dispatchGestureLifecycleEvent() {}
