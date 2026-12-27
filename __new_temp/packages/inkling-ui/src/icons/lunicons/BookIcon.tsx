import type { SVGProps } from "react";

export function BookIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M8 3H17.5A1.5 1.5 0 0 1 19 4.5V19.5A1.5 1.5 0 0 1 17.5 21H7A2 2 0 0 1 5 19V6A3 3 0 0 1 8 3Z"/>
      <path d="M19 17H7a2 2 0 0 0-2 2"/>
      <path d="M10 8H15"/>
      <path d="M10 12H13"/>
    </svg>
  );
}
