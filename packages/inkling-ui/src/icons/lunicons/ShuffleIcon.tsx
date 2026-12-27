import type { SVGProps } from "react";

export function ShuffleIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M3 7H6C11 7 13 17 18 17H21"/>
      <path d="M3 17H6C11 17 13 7 18 7H21"/>
      <path d="M18 4L21 7L18 10"/>
      <path d="M18 14L21 17L18 20"/>
    </svg>
  );
}
