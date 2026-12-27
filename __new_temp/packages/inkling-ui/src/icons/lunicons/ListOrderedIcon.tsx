import type { SVGProps } from "react";

export function ListOrderedIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M3 5L5 3V9"/>
      <path d="M3 16a2 2 0 1 1 3.4 1.4L3 21H7"/>
      <path d="M11 6H21"/>
      <path d="M11 18H21"/>
    </svg>
  );
}
