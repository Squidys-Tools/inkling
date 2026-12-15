import type { SVGProps } from "react";

export function DatabaseIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M4 6a8 3 0 1 0 16 0a8 3 0 1 0-16 0Z"/>
      <path d="M4 6V18a8 3 0 0 0 16 0V6"/>
      <path d="M4 12a8 3 0 0 0 16 0"/>
    </svg>
  );
}
