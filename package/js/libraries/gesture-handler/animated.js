// `Animated.event` with the native driver, whose native half listens to the
// events of a view: here the event sets the values that it maps, and its
// listener is called.
function applyMapping(mapping, value) {
  if (typeof mapping?.setValue === 'function') mapping.setValue(value);
  else for (const key in mapping) applyMapping(mapping[key], value?.[key]);
}

export function driveAnimated(animatedEvent, event) {
  if (!animatedEvent?.__isNative) return;
  applyMapping(animatedEvent._argMapping[0], event);
  animatedEvent._callListeners(event);
}
