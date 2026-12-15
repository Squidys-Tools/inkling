import type { SVGProps } from "react";

export function UndoIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M4 13L5.51 11.49A8.49 8.49 0 0 1 20 17.49"/>
      <path d="M4 7V13H10"/>
    </svg>
  );
}
