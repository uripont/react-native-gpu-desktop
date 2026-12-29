// react-native-gesture-handler/src/RNGestureHandlerModule: its native
// module. Recognition is the library's own, written in JavaScript for the
// web (src/web); what is different here is where pointer events come from
// (pointer.js) and where the results go. Versions 2 and 3 call it
// differently, and what only one of them calls says so.
import { DeviceEventEmitter, NativeModules } from 'react-native';
import { ActionType } from 'react-native-gesture-handler/src/ActionType';
import { MountRegistry } from 'react-native-gesture-handler/src/mountRegistry';
import { Gestures } from 'react-native-gesture-handler/src/web/Gestures';
import { NativeGestureRole } from 'react-native-gesture-handler/src/web/interfaces';
import InteractionManager from 'react-native-gesture-handler/src/web/tools/InteractionManager';
import NodeManager from 'react-native-gesture-handler/src/web/tools/NodeManager';

import { driveAnimated } from './animated';
import { isButton, reportToButton } from './Button';
import { boundsOf, PointerEvents } from './pointer';

/** What a handler asks of the view it is attached to. */
class Delegate {
  view = null;

  /** `view` is the view or its tag. */
  init(view, handler) {
    this.handler = handler;
    const tag = view.__nativeTag ?? view;
    const native = handler instanceof Gestures.NativeViewGestureHandler;
    const button = native && isButton(tag);
    this.view = {
      style: {},
      hasAttribute: () => false,
      onButtonEvent: (name, event) => reportToButton(tag, name, event),
      tag,
      // A tag's view is known once the pointer reaches it.
      element: view === tag ? null : view,
      // A mouse does not drag a ScrollView or a TextInput, so there is
      // nothing for a gesture to compete with.
      deaf: native && !button,
    };
    if (native) {
      handler.buttonRole = button; // version 2
      handler.role = button ? NativeGestureRole?.Button : null; // version 3
    }
    this.events = new PointerEvents(this.view, handler instanceof Gestures.HoverGestureHandler);
    handler.attachEventManager(this.events);
    // Version 2 makes a disabled handler listen as well.
    this.onEnabledChange();
  }

  measureView() {
    const { left, top, right, bottom } = boundsOf(this.view?.element);
    return { pageX: left, pageY: top, width: right - left, height: bottom - top };
  }

  absoluteToLocal(x, y) {
    const { left, top } = boundsOf(this.view?.element);
    return { x: x - left, y: y - top };
  }

  isPointerInBounds({ x, y }) {
    const { pageX, pageY, width, height } = this.measureView();
    return x >= pageX && x <= pageX + width && y >= pageY && y <= pageY + height;
  }

  onActivate() {
    // As on iOS, a recognised gesture takes the press from what is under it.
    if (!(this.handler instanceof Gestures.NativeViewGestureHandler)) NativeModules.RNGPUTouches.cancel();
  }

  // Version 2 says so before the handler has changed, version 3 after.
  onEnabledChange(enabled = this.handler?.enabled) {
    if (enabled) this.events?.registerListeners();
    else this.events?.unregisterListeners();
  }

  reset() {
    this.events?.resetManager();
  }

  destroy() {
    this.events?.unregisterListeners();
  }

  detach() {
    this.destroy();
    this.view = null;
    this.events = null;
  }

  updateDOM() {}
  onBegin() {}
  onEnd() {}
  onCancel() {}
  onFail() {}
}

/** Components with handlers of the older API, whose props may hold an `Animated.event`. */
const components = new Map();
MountRegistry.addMountListener((gesture) => gesture.props && components.set(gesture.handlerTag, gesture));
MountRegistry.addUnmountListener((gesture) => components.delete(gesture.handlerTag));

// Reanimated's worklets run on this thread, so they are called like the
// other callbacks: by the library's listener for these two events.
const receiversOf = (handlerTag, actionType) => {
  const receive = (name, prop) => (event) => {
    if (actionType === ActionType.NATIVE_ANIMATED_EVENT) {
      driveAnimated(components.get(handlerTag)?.props[prop], event);
    }
    DeviceEventEmitter.emit(name, event.nativeEvent);
  };
  return {
    onGestureHandlerEvent: receive('onGestureHandlerEvent', 'onGestureEvent'),
    onGestureHandlerStateChange: receive('onGestureHandlerStateChange', 'onHandlerStateChange'),
  };
};

function configure(handlerTag, config) {
  const handler = NodeManager.getHandler(handlerTag);
  handler.updateGestureConfig(config);
  InteractionManager.instance.configureInteractions(handler, config);
}

export default {
  createGestureHandler(name, handlerTag, config) {
    const Handler = Gestures[name];
    if (!Handler) throw new Error(`react-native-gesture-handler: ${name} is not supported on desktop.`);
    NodeManager.createGestureHandler(handlerTag, new Handler(new Delegate()));
    configure(handlerTag, config);
  },

  /** In version 3 a detector passes the props that receive the events. */
  attachGestureHandler(handlerTag, view, actionType, propsRef, hostDetector) {
    const receivers = propsRef ?? { current: receiversOf(handlerTag, actionType) };
    NodeManager.getHandler(handlerTag).init(view, receivers, actionType, hostDetector);
  },

  dropGestureHandler: (handlerTag) => NodeManager.dropGestureHandler(handlerTag),
  flushOperations() {},

  // Version 2.
  install: () => true,
  updateGestureHandler: configure,
  handleSetJSResponder() {},
  handleClearJSResponder() {},

  // Version 3.
  installUIRuntimeBindings: () => true,
  getGestureHandlerNode: (handlerTag) => NodeManager.getHandler(handlerTag),
  detachGestureHandler: (handlerTag, hostDetector) => NodeManager.detachGestureHandler(handlerTag, hostDetector),
  setGestureHandlerConfig: (handlerTag, config) => NodeManager.getHandler(handlerTag).setGestureConfig(config),
  updateGestureHandlerConfig: (handlerTag, config) => NodeManager.getHandler(handlerTag).updateGestureConfig(config),
  configureRelations(handlerTag, relations) {
    if (!NodeManager.hasHandler(handlerTag)) return;
    InteractionManager.instance.configureInteractions(NodeManager.getHandler(handlerTag), relations);
  },
};
