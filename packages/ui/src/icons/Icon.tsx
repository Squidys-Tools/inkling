import type { ComponentType, SVGProps } from "react";

export type IconComponent = ComponentType<SVGProps<SVGSVGElement>>;

type IconProps = Omit<SVGProps<SVGSVGElement>, "width" | "height"> & {
  icon: IconComponent;
  size?: number;
};

export function Icon({ icon: Svg, size = 24, ...props }: IconProps) {
  return <Svg width={size} height={size} {...props} />;
}
