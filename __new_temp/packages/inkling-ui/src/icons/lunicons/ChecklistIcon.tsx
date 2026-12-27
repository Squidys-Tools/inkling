import type { SVGProps } from "react";

export function ChecklistIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M3 6L5 8L9 4"/>
      <path d="M3 12L5 14L9 10"/>
      <path d="M5 18h0"/>
      <path d="M12 6H21"/>
      <path d="M12 12H21"/>
      <path d="M12 18H21"/>
    </svg>
  );
}
