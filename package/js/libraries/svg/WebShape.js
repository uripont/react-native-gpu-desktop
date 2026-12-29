// react-native-svg's elements, as the web version of the library makes them,
// but rendered as this host's element instead of the browser's. The host
// draws an outermost <svg> and all below it as one picture, so only that one
// has a place on screen: it is laid out like a View and takes the touches.
import * as React from 'react';
import { StyleSheet } from 'react-native';
import { get } from 'react-native/Libraries/NativeComponent/NativeComponentRegistry';
import SvgTouchableMixin from 'react-native-svg/src/lib/SvgTouchableMixin';
import { hasTouchableProperty } from 'react-native-svg/src/web/utils/hasProperty';
import { prepare } from 'react-native-svg/src/web/utils/prepare';

const Element = get('RNGPUSvgElement', () => ({
  uiViewClassName: 'RNGPUSvgElement',
  validAttributes: { name: true, attributes: true },
}));

/** True in an <svg>, where another one is only a part of it. */
const Inside = React.createContext(false);

/** The props that are the View's rather than the drawing's. */
const isViewProp = (name) =>
  /^(on[A-Z]|accessib|aria-|importantForA)/.test(name) ||
  ['testID', 'nativeID', 'pointerEvents', 'hitSlop', 'focusable', 'role'].includes(name);

/** The props the host writes as attributes: it reads numbers, strings and lists of them. */
const attributesOf = (props) =>
  JSON.stringify(props, (name, value) => {
    if (typeof value === 'function') return undefined;
    if (value && typeof value === 'object' && !Array.isArray(value) && value !== props) return undefined;
    return name && isViewProp(name) ? undefined : value;
  });

/** An <svg> is as large as it says, or fills its parent, as on iOS and Android. */
function sizeOf({ width, height, position }) {
  if (width === undefined && height === undefined) {
    return position === 'absolute' ? null : { width: '100%', height: '100%' };
  }
  const length = (value) => (/%$/.test(value) || Number.isNaN(parseFloat(value)) ? value : parseFloat(value));
  return width && height ? { width: length(width), height: length(height), flex: 0 } : null;
}

const flat = { position: 'absolute' };

/** Text between tags is an element of its own here. */
const withText = (children) =>
  React.Children.map(children, (child) =>
    typeof child === 'string' || typeof child === 'number' ? (
      <Element name="#text" attributes={JSON.stringify({ text: String(child) })} style={flat} />
    ) : (
      child
    ),
  );

export class WebShape extends React.Component {
  static contextType = Inside;

  elementRef = React.createRef();
  // What setNativeProps changed. As on iOS and Android, a render leaves it
  // in place until the prop itself is given another value.
  changed = {};
  rendered = this.props;

  constructor(props) {
    super(props);
    if (hasTouchableProperty(props)) SvgTouchableMixin(this);
  }

  // Touchable asks where the element is; the host's events say it.
  _remeasureMetricsOnActivation = () => {};

  prepareProps(props) {
    return props;
  }

  /** The element's attributes, with those in its style, and the rest of its props. */
  read(props) {
    // onClick is onPress again, which the responder props answer already.
    const { style, children, ref, onClick, ...clean } = prepare(this, this.prepareProps(props));
    return { attributes: { ...clean, ...StyleSheet.flatten(style) }, children };
  }

  setElement = (element) => {
    this.elementRef.current = element;
    if (element) {
      // Reanimated updates the host's element itself.
      this.setAttributes = element.setNativeProps.bind(element);
      element.setNativeProps = (props) => this.setNativeProps(props);
    }
    const { forwardedRef } = this.props;
    if (typeof forwardedRef === 'function') forwardedRef(element);
    else if (forwardedRef) forwardedRef.current = element;
  };

  // Animated passes props, and Reanimated passes them in `style`.
  setNativeProps({ style, ...props }) {
    Object.assign(this.changed, props, StyleSheet.flatten(style));
    const { attributes } = this.read({ ...this.props, ...this.changed });
    if (this.elementRef.current) this.setAttributes({ attributes: attributesOf(attributes) });
  }

  measure(...args) {
    this.elementRef.current?.measure(...args);
  }

  measureInWindow(...args) {
    this.elementRef.current?.measureInWindow(...args);
  }

  render() {
    for (const name of Object.keys(this.changed)) {
      if (this.props[name] !== this.rendered[name]) delete this.changed[name];
    }
    this.rendered = this.props;
    const { attributes, children } = this.read({ ...this.props, ...this.changed });
    const element = { ref: this.setElement, name: this.tag, attributes: attributesOf(attributes) };
    if (this.context) {
      return (
        <Element {...element} style={flat}>
          {withText(children)}
        </Element>
      );
    }
    const viewProps = Object.fromEntries(Object.entries(attributes).filter(([name]) => isViewProp(name)));
    return (
      <Element {...viewProps} {...element} style={[this.props.style, sizeOf(attributes)]}>
        <Inside.Provider value={true}>{withText(children)}</Inside.Provider>
      </Element>
    );
  }
}
