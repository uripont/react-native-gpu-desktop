// Desktop override of the `scheduler` package's native entry, the module
// React's renderer schedules its work through. Upstream maps every export
// straight onto the host's RuntimeScheduler binding
// (globalThis.nativeRuntimeScheduler); so does this one, except for
// unstable_scheduleCallback.
//
// React stores the task unstable_scheduleCallback returns on the root
// (root.callbackNode) after the call returns, and treats it as pending
// until it runs: a later update at the same priority reuses it instead of
// scheduling another. On the mobile hosts the RuntimeExecutor is an
// asynchronous queue, so the callback always runs after that bookkeeping.
// This host's executor (package/fabric/src/fabric_host.cpp) runs work
// inline when nothing else is running, so a callback scheduled from a
// host-driven entry point (a timer, requestAnimationFrame, the microtask
// drain after them) ran inside the call, and React then kept the finished
// task as pending: from then on no update outside a discrete event (a
// timer, an animation frame, a store pushing state) rendered until the
// next press. Handing the task to the native scheduler from a microtask
// restores the asynchronous contract the renderer assumes.
//
// The global itself stays the host object: Fabric's completeRoot reads it
// back as a RuntimeSchedulerBinding, so it cannot be swapped for a JS
// wrapper in prelude.js.
const native = globalThis.nativeRuntimeScheduler;
if (native == null) {
  throw new Error('scheduler override: the host installed no nativeRuntimeScheduler');
}

const scheduleNative = native.unstable_scheduleCallback;
const cancelNative = native.unstable_cancelCallback;

function enqueue(fn) {
  if (typeof queueMicrotask === 'function') {
    queueMicrotask(fn);
  } else {
    Promise.resolve().then(fn);
  }
}

export function unstable_scheduleCallback(priority, callback) {
  const task = { callback, native: null };
  enqueue(() => {
    if (task.callback === null) return; // cancelled before it was handed over
    task.native = scheduleNative(priority, (didTimeout) => {
      const run = task.callback;
      task.callback = null;
      // A returned continuation is kept and re-run by the native scheduler.
      return run === null ? null : run(didTimeout);
    });
  });
  return task;
}

export function unstable_cancelCallback(task) {
  task.callback = null;
  if (task.native !== null) cancelNative(task.native);
}

export const unstable_ImmediatePriority = native.unstable_ImmediatePriority;
export const unstable_UserBlockingPriority = native.unstable_UserBlockingPriority;
export const unstable_NormalPriority = native.unstable_NormalPriority;
export const unstable_LowPriority = native.unstable_LowPriority;
export const unstable_IdlePriority = native.unstable_IdlePriority;
export const unstable_getCurrentPriorityLevel = native.unstable_getCurrentPriorityLevel;
export const unstable_shouldYield = native.unstable_shouldYield;
export const unstable_requestPaint = native.unstable_requestPaint;
export const unstable_now = native.unstable_now;

// Upstream's native entry leaves these unimplemented too.
function throwNotImplemented() {
  throw Error('Not implemented.');
}
export const unstable_Profiling = null;
export const unstable_forceFrameRate = throwNotImplemented;
export const unstable_next = throwNotImplemented;
export const unstable_runWithPriority = throwNotImplemented;
export const unstable_wrapCallback = throwNotImplemented;
