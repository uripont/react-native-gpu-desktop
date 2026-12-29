// react-native-reanimated/src/css/platform: CSS transitions and animations
// run in its native module, which this host does not have, or in the
// browser. Here a style change takes effect at once.
export class CSSManager {
  update() {}
  unmountCleanup() {}
}

export class CSSKeyframesRuleImpl {
  constructor(keyframes) {
    this.cssRules = keyframes;
    this.name = 'keyframes';
    this.cssText = '';
    this.length = Object.keys(keyframes).length;
  }
}
