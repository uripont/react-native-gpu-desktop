// Desktop override of react-native/Libraries/Pressability/HoverState:
// core RN enables hover only on web (mobile has no pointer), and the
// macOS/Windows forks patch this file the same way. The desktop host
// dispatches W3C pointer enter/leave from a real pointer, so hover is
// simply on; a future touch-screen device profile would toggle it.
export function isHoverEnabled() {
  return true;
}
