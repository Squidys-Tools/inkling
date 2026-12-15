import type { SVGProps } from "react";

export function UnlinkIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M6.34 10.59L5.64 11.29C3.68 13.25 3.68 16.41 5.64 18.36C7.59 20.32 10.75 20.32 12.71 18.36L13.41 17.66"/>
      <path d="M10.59 6.34L11.29 5.64C13.25 3.68 16.41 3.68 18.36 5.64C20.32 7.59 20.32 10.75 18.36 12.71L17.66 13.41"/>
      <path d="M4 4L6 6"/>
      <path d="M18 18L20 20"/>
    </svg>
  );
}
