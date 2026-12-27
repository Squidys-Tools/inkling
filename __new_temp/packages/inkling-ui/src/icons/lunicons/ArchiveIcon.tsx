import type { SVGProps } from "react";

export function ArchiveIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <rect x="3" y="3" width="18" height="5" rx="2"/>
      <path d="M5 8V17a3 3 0 0 0 3 3h8a3 3 0 0 0 3-3V8"/>
      <path d="M10 13H14"/>
    </svg>
  );
}
