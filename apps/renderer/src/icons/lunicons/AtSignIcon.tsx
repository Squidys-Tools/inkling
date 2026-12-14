import type { SVGProps } from "react";

export function AtSignIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <circle cx="12" cy="12" r="3"/>
      <path d="M15 9v4.5a2.5 2.5 0 0 0 5 0V12A8 8 0 1 0 14.74 19.52"/>
    </svg>
  );
}
