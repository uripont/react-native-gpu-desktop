// Pointer events for gesture handlers. GestureHandlerRootView hands over
// what happens anywhere inside it; from there an event goes to the handlers
// on the view under the pointer and on those around it, innermost first.
import { MouseButton } from 'react-native-gesture-handler/src/handlers/gestureHandlerCommon';
import { PointerType } from 'react-native-gesture-handler/src/PointerType';
import { EventTypes } from 'react-native-gesture-handler/src/web/interfaces';
import EventManager from 'react-native-gesture-handler/src/web/tools/EventManager';

const nowhere = { left: 0, top: 0, right: 0, bottom: 0 };

/** Where a view is; for one with `display: contents`, where its children are. */
export function boundsOf(element) {
  const { left, top, right, bottom } = element?.getBoundingClientRect() ?? nowhere;
  if (right > left || bottom > top) return { left, top, right, bottom };
  const inside = Array.from(element?.children ?? [], boundsOf).filter((box) => box !== nowhere);
  if (inside.length === 0) return nowhere;
  return {
    left: Math.min(...inside.map((box) => box.left)),
    top: Math.min(...inside.map((box) => box.top)),
    right: Math.max(...inside.map((box) => box.right)),
    bottom: Math.max(...inside.map((box) => box.bottom)),
  };
}

/** The listening managers by the tag of their view. */
const listening = new Map();

/** One handler's events. */
export class PointerEvents extends EventManager {
  constructor(view, hover) {
    super(view);
    this.hover = hover;
  }

  registerListeners() {
    if (this.view.deaf) return;
    const { tag } = this.view;
    if (!listening.has(tag)) listening.set(tag, new Set());
    listening.get(tag).add(this);
  }

  unregisterListeners() {
    const managers = listening.get(this.view.tag);
    managers?.delete(this);
    if (managers?.size === 0) listening.delete(this.view.tag);
  }

  down(event) {
    if (this.hover) return;
    this.activePointersCounter = 1;
    this.markAsInBounds(event.pointerId);
    this.onPointerDown(this.adapt(event, EventTypes.DOWN));
  }

  move(event) {
    const rect = boundsOf(this.view.element);
    const { clientX: x, clientY: y } = event;
    const inside = x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
    const wasInside = this.pointersInBounds.includes(event.pointerId);
    if (inside === wasInside || this.hover) {
      const adapted = this.adapt(event, EventTypes.MOVE);
      if (inside || this.hover) this.onPointerMove(adapted);
      else this.onPointerOutOfBounds(adapted);
    } else if (inside) {
      this.onPointerEnter(this.adapt(event, EventTypes.ENTER));
      this.markAsInBounds(event.pointerId);
    } else {
      this.onPointerLeave(this.adapt(event, EventTypes.LEAVE));
      this.markAsOutOfBounds(event.pointerId);
    }
  }

  // A handler that was reset since the press does not hear of its end.
  up(event) {
    if (this.activePointersCounter === 0) return;
    this.activePointersCounter = 0;
    this.markAsOutOfBounds(event.pointerId);
    this.onPointerUp(this.adapt(event, EventTypes.UP));
  }

  cancel(event) {
    this.onPointerCancel(this.adapt(event, EventTypes.CANCEL));
    this.resetManager();
  }

  over(event) {
    this.onPointerMoveOver(this.adapt(event, EventTypes.ENTER));
  }

  out(event) {
    this.onPointerMoveOut(this.adapt(event, EventTypes.LEAVE));
  }

  adapt(event, eventType) {
    const { left, top } = boundsOf(this.view.element);
    const { clientX: x, clientY: y, pointerId } = event;
    return {
      x,
      y,
      offsetX: x - left,
      offsetY: y - top,
      pointerId,
      eventType,
      pointerType: PointerType.MOUSE,
      button: MouseButton.LEFT,
      time: performance.now(),
    };
  }
}

/** The managers on a view and on those around it, innermost first. */
function managersFrom(target) {
  const found = [];
  for (let element = target; element; element = element.parentElement) {
    for (const manager of listening.get(element.__nativeTag) ?? []) {
      manager.view.element = element;
      found.push(manager);
    }
  }
  return found;
}

/** Who follows the press, from its start to its end. */
let pressed = [];
/** Hover handlers the pointer is over, and the view that says so. */
let hovered = [];
let under = null;

const isListening = (manager) => listening.get(manager.view.tag)?.has(manager);

function send(managers, what, event) {
  for (const manager of managers) if (isListening(manager)) manager[what](event);
}

function hover(target, event) {
  if (target === under) return;
  under = target;
  const now = managersFrom(target).filter((manager) => manager.hover);
  send(hovered.filter((manager) => !now.includes(manager)), 'out', event);
  send(now.filter((manager) => !hovered.includes(manager)), 'over', event);
  hovered = now;
}

// One root view may be inside another, and each passes an event on.
let last = null;
const once = (receive) => (e) => {
  if (last === e.nativeEvent) return;
  last = e.nativeEvent;
  receive(e.nativeEvent, e.target);
};

const noop = () => {};

/** The props with which a root view listens. */
export const rootProps = {
  // The renderer emits these only where somebody listens, and React
  // Native's view config does not tell it of the capturing listeners.
  onPointerDown: noop,
  onPointerMove: noop,
  onPointerUp: noop,
  onPointerCancel: noop,
  onPointerDownCapture: once((event, target) => {
    pressed = managersFrom(target).filter((manager) => !manager.hover);
    send(pressed, 'down', event);
  }),
  onPointerMoveCapture: once((event, target) => {
    if (event.buttons) send(pressed, 'move', event);
    else hover(target, event);
    send(hovered, 'move', event);
  }),
  onPointerUpCapture: once((event) => {
    send(pressed, 'up', event);
    pressed = [];
  }),
  onPointerCancelCapture: once((event) => {
    send(pressed, 'cancel', event);
    pressed = [];
  }),
  onPointerLeave: (e) => hover(null, e.nativeEvent),
};
