/**
 * The CSS color for a number from processColor: alpha in the top byte, then
 * red, green and blue.
 */
export function cssColor(color) {
  if (color == null) return undefined;
  const c = color >>> 0;
  return `rgba(${(c >> 16) & 255}, ${(c >> 8) & 255}, ${c & 255}, ${(c >>> 24) / 255})`;
}
