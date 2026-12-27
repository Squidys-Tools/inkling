import type { SVGProps } from "react";

export function Heading2Icon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M4 6V18"/>
      <path d="M12 6V18"/>
      <path d="M4 12H12"/>
      <path d="M16 10.5a2.5 2.5 0 1 1 4.42 1.61L16 18H21"/>
    </svg>
  );
}
