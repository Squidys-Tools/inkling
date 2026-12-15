import type { SVGProps } from "react";

export function CopyIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M4 12.24A3 3 0 0 1 3 10V6a3 3 0 0 1 3-3h4a3 3 0 0 1 2.24 1"/>
      <rect x="8" y="8" width="12" height="12" rx="3"/>
    </svg>
  );
}
