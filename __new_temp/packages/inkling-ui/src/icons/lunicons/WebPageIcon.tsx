import type { SVGProps } from "react";

export function WebPageIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <rect x="3" y="3" width="18" height="18" rx="4"/>
      <path d="M3 11H21"/>
      <path d="M7 7h0"/>
      <path d="M11 7h0"/>
      <path d="M7 16H17"/>
    </svg>
  );
}
