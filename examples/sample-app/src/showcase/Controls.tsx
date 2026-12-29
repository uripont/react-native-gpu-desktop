import * as React from 'react';
import { css, html } from 'react-strict-dom';

type Props = {
  label: string;
  onPress(): void;
  selected?: boolean;
  primary?: boolean;
  disabled?: boolean;
};

export function Button({ label, onPress, selected, primary, disabled }: Props) {
  return (
    <html.button
      aria-pressed={selected}
      disabled={disabled}
      onClick={onPress}
      style={[styles.button, selected && styles.selected, primary && styles.primary, disabled && styles.disabled]}
    >
      <html.span style={[styles.label, primary && styles.primaryLabel]}>{label}</html.span>
    </html.button>
  );
}

const styles = css.create({
  button: {
    display: 'flex', alignItems: 'center', justifyContent: 'center', minHeight: 24, paddingLeft: 13, paddingRight: 13, paddingTop: 7, paddingBottom: 7,
    borderRadius: 7, borderWidth: 1, borderStyle: 'solid', borderColor: '#36424a',
    backgroundColor: { default: '#192329', ':hover': '#26343d' },
    cursor: 'pointer',
  },
  selected: { borderColor: '#3FA9D6', backgroundColor: '#13303C' },
  primary: { backgroundColor: { default: '#61DAFB', ':hover': '#8BE6FF' }, borderColor: '#61DAFB' },
  disabled: { opacity: 0.45 },
  label: { color: '#edf2ee', fontSize: 13, fontWeight: 600 },
  primaryLabel: { color: '#071019' },
});
