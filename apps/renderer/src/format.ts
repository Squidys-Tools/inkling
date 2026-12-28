const BYTE_UNITS = ["KB", "MB", "GB", "TB"] as const;

export function formatByteSize(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < BYTE_UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(value >= 10 ? 0 : 1)} ${BYTE_UNITS[unit]}`;
}

const dateFormatter = (options: Intl.DateTimeFormatOptions) => {
  let held: Intl.DateTimeFormat | undefined;
  return (value: number | string | Date) => {
    const formatter = (held ??= new Intl.DateTimeFormat(undefined, options));
    return formatter.format(typeof value === "string" ? new Date(value) : value);
  };
};

let defaultNumberFormat: Intl.NumberFormat | undefined;
export function formatNumber(value: number): string {
  return (defaultNumberFormat ??= new Intl.NumberFormat()).format(value);
}

export const dayAndMonth = dateFormatter({ month: "short", day: "numeric" });
export const dayMonthYear = dateFormatter({ month: "short", day: "numeric", year: "numeric" });
export const monthDayStamp = dateFormatter({ month: "short", day: "2-digit" });
export const fullDate = dateFormatter({ month: "long", day: "numeric", year: "numeric" });
