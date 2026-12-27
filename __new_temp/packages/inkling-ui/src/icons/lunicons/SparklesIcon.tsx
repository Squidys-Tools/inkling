import type { SVGProps } from "react";

export function SparklesIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M10 7Q11.5 12.5 17 14Q11.5 15.5 10 21Q8.5 15.5 3 14Q8.5 12.5 10 7Z"/>
      <path d="M18 3V9"/>
      <path d="M15 6H21"/>
    </svg>
  );
}
