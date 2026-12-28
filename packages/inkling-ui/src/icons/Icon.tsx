import { type ComponentType, memo, type SVGProps } from "react";

export type IconComponent = ComponentType<SVGProps<SVGSVGElement>>;

type IconProps = Omit<SVGProps<SVGSVGElement>, "width" | "height"> & {
  icon: IconComponent;
  size?: number;
};

const DEFAULT_ICON_SIZE = 24;

export const Icon = memo(function Icon({
  icon: Svg,
  size = DEFAULT_ICON_SIZE,
  ...props
}: IconProps) {
  return <Svg width={size} height={size} {...props} />;
});
