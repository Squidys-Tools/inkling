import type { ControlId } from "./controls.ts";
import * as stylex from "@stylexjs/stylex";
import { type ChangeEvent, memo, useCallback } from "react";
import { srOnly } from "./a11y.ts";
import { color, font, motion, radius, space, text } from "./tokens.stylex.ts";

const SegmentOption = memo(function SegmentOption({
  name,
  value,
  label,
  checked,
  srOnlyClassName,
  onSelect,
}: {
  name: string;
  value: string;
  label: string;
  checked: boolean;
  srOnlyClassName: string | undefined;
  onSelect: (event: ChangeEvent<HTMLInputElement>) => void;
}) {
  return (
    <label {...stylex.props(styles.item, checked && styles.checked)}>
      <input
        type="radio"
        name={name}
        value={value}
        checked={checked}
        onChange={onSelect}
        className={srOnlyClassName}
      />
      {label}
    </label>
  );
});

/** One choice among a few, as native radios. It has no surface of its own; pass one in `style`. */
export function SegmentedControl<Value extends string>({
  name,
  control,
  label,
  options,
  value,
  onChange,
  disabled,
  style,
}: {
  /** Groups the radios, so it must be unique on the page. */
  name: string;
  /** The id programs `select` it by, where it is an app control. */
  control?: ControlId;
  /** Read by screen readers; not shown. */
  label: string;
  options: readonly { value: Value; label: string }[];
  value: Value;
  onChange: (value: Value) => void;
  disabled?: boolean;
  style?: stylex.StyleXStyles;
}) {
  const srOnlyProps = stylex.props(srOnly);
  const handleSelect = useCallback(
    (event: ChangeEvent<HTMLInputElement>) => {
      onChange(event.currentTarget.value as Value);
    },
    [onChange],
  );

  return (
    <fieldset disabled={disabled} data-control={control} {...stylex.props(styles.root, style)}>
      <legend {...srOnlyProps}>{label}</legend>
      {options.map((option) => (
        <SegmentOption
          key={option.value}
          name={name}
          value={option.value}
          label={option.label}
          checked={option.value === value}
          srOnlyClassName={srOnlyProps.className}
          onSelect={handleSelect}
        />
      ))}
    </fieldset>
  );
}

const styles = stylex.create({
  root: {
    position: "relative",
    display: "flex",
    alignItems: "center",
    gap: "2px",
    minWidth: 0,
    margin: 0,
    padding: "3px",
    borderWidth: 0,
    borderRadius: radius.tile,
    opacity: { default: 1, ":disabled": 0.42 },
  },
  item: {
    display: "inline-flex",
    flex: "0 0 auto",
    alignItems: "center",
    justifyContent: "center",
    height: "28px",
    paddingInline: space.s3,
    borderRadius: radius.control,
    color: { default: color.muted, ":hover": color.inkSoft },
    backgroundColor: { default: "transparent", ":hover": color.overlayHover },
    fontFamily: font.body,
    fontSize: text.md,
    fontWeight: 500,
    lineHeight: "16px",
    whiteSpace: "nowrap",
    cursor: "pointer",
    userSelect: "none",
    transitionProperty: "color, background-color, box-shadow",
    transitionDuration: motion.micro,
    transitionTimingFunction: motion.standard,
    outline: { default: "none", ":has(input:focus-visible)": `2px solid ${color.accent}` },
    outlineOffset: "1px",
  },
  checked: {
    color: { default: color.ink, ":hover": color.ink },
    backgroundColor: color.selectedFill,
    boxShadow: `inset 0 1px 0 ${color.selectedSheen}, inset 0 0 0 1px ${color.selectedEdge}, 0 1px 3px ${color.shadow}`,
  },
});
