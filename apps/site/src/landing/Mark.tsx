// A text "+" or "×" sits off centre in a round button by an amount that changes with
// the font, so round buttons draw their mark as a path centred in its own box.
export function Mark({ kind, size }: { kind: "plus" | "close"; size: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      aria-hidden="true"
      style={{ display: "block" }}
    >
      <path d={kind === "plus" ? "M8 2.5v11M2.5 8h11" : "M3.5 3.5l9 9M12.5 3.5l-9 9"} />
    </svg>
  );
}
