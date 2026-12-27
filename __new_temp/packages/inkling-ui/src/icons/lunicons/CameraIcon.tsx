import type { SVGProps } from "react";

export function CameraIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M3 17V9A2 2 0 0 1 5 7H6.46A1 1 0 0 0 7.3 6.55L8.55 4.67A1.5 1.5 0 0 1 9.8 4H14.2A1.5 1.5 0 0 1 15.45 4.67L16.7 6.55A1 1 0 0 0 17.54 7H19A2 2 0 0 1 21 9V17A3 3 0 0 1 18 20H6A3 3 0 0 1 3 17Z"/>
      <circle cx="12" cy="12" r="3"/>
    </svg>
  );
}
