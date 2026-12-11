// Same arrow as the footer, mirrored about its centre for Previous.
export function Arrow({ previous = false }: { previous?: boolean }) {
  return (
    <svg
      width="18"
      height="18"
      viewBox="0 0 14 14"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      aria-hidden="true"
      style={{ transform: previous ? "rotate(180deg)" : undefined }}
    >
      <path d="M1 7h11.5M7.5 2l5 5-5 5" />
    </svg>
  );
}
