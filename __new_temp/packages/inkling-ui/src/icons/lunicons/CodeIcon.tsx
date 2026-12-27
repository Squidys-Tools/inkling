import type { SVGProps } from "react";

export function CodeIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M7 8L3 12L7 16"/>
      <path d="M17 8L21 12L17 16"/>
      <path d="M13.5 5L10.5 19"/>
    </svg>
  );
}
