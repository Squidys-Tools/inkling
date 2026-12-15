import type { SVGProps } from "react";

export function PaletteIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M12 3C17.5 3 21 6.8 21 11C21 13.8 19 15 17 15H16C14.6 15 13.7 16.2 14.6 17.4C15.2 18.8 14.8 21 12 21C7 21 3 17 3 12C3 7 7 3 12 3Z"/>
      <path d="M8 9h0"/>
      <path d="M12 7h0"/>
      <path d="M16 9h0"/>
      <path d="M8 14h0"/>
    </svg>
  );
}
