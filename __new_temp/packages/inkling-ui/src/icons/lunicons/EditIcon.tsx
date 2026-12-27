import type { SVGProps } from "react";

export function EditIcon(props: SVGProps<SVGSVGElement>) {
  return (
    <svg width="24" height="24" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" {...props}>
      <path d="M11 4H7a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-4"/>
      <path d="M9 15L10.41 10.76L16.59 4.59A2 2 0 0 1 19.41 7.41L13.24 13.59Z"/>
      <path d="M14.46 6.71L17.29 9.54"/>
    </svg>
  );
}
