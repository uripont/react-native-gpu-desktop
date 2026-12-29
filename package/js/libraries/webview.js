// Desktop WebView: a react-native-webview-shaped component over the
// RNGPUWebView host component (registered by the desktop shell's Fabric
// host). Same JS contract as mobile: apps pass source={{uri}} or {{html}}, receive
// onLoadStart/onLoadEnd/onNavigationStateChange, and drive the engine
// through ref methods (goBack, reload, injectJavaScript, ...). The shell
// renders it as a WKWebView overlay on macOS (feature `webview-system`);
// other platforms have no webview.
import * as React from 'react';
import { get } from 'react-native/Libraries/NativeComponent/NativeComponentRegistry';
import { dispatchCommand } from 'react-native/Libraries/ReactNative/RendererProxy';

const NativeWebView = get('RNGPUWebView', () => ({
  uiViewClassName: 'RNGPUWebView',
  validAttributes: {
    sourceUri: true,
  },
  directEventTypes: {
    topLoadStart: { registrationName: 'onLoadStart' },
    topLoadEnd: { registrationName: 'onLoadEnd' },
    topNavigationStateChange: { registrationName: 'onNavigationStateChange' },
    topMessage: { registrationName: 'onMessage' },
  },
}));

// Markup goes to the engine as a data: URL, so it has no baseUrl.
const uriOf = ({ uri, html } = {}) =>
  uri || (html ? `data:text/html;charset=utf-8,${encodeURIComponent(html)}` : '');

/**
 * @type {React.ForwardRefExoticComponent<{
 *   source: {uri: string} | {html: string},
 *   style?: import('react-native').StyleProp<import('react-native').ViewStyle>,
 *   onNavigationStateChange?: (event: {nativeEvent: {
 *     url?: string, title?: string, loading?: boolean,
 *     canGoBack?: boolean, canGoForward?: boolean,
 *   }}) => void,
 * } & React.RefAttributes<{
 *   goBack: () => void, goForward: () => void, reload: () => void,
 *   stopLoading: () => void, loadUrl: (url: string) => void,
 *   injectJavaScript: (script: string) => void,
 * }>>}
 */
const WebView = React.forwardRef(function WebView(props, ref) {
  const { source, style, ...rest } = props;
  const nodeRef = React.useRef(null);

  React.useImperativeHandle(ref, () => ({
    goBack: () => dispatchCommand(nodeRef.current, 'goBack', []),
    goForward: () => dispatchCommand(nodeRef.current, 'goForward', []),
    reload: () => dispatchCommand(nodeRef.current, 'reload', []),
    stopLoading: () => dispatchCommand(nodeRef.current, 'stopLoading', []),
    loadUrl: (url) => dispatchCommand(nodeRef.current, 'loadUrl', [url]),
    injectJavaScript: (script) =>
      dispatchCommand(nodeRef.current, 'injectJavaScript', [script]),
  }));

  return React.createElement(NativeWebView, {
    ...rest,
    ref: nodeRef,
    style,
    sourceUri: uriOf(source ?? undefined),
  });
});

export default WebView;
