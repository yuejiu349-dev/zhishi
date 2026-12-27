/// 本地日期工具：全部以用户本机时区计算 YYYY-MM-DD，避免 UTC 跨日误差。

export function toDateString(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function todayString(): string {
  return toDateString(new Date());
}

export function parseDateString(value: string): Date {
  const [year, month, day] = value.split("-").map((part) => Number(part));
  return new Date(year, (month ?? 1) - 1, day ?? 1);
}

export function addDays(value: string, days: number): string {
  const date = parseDateString(value);
  date.setDate(date.getDate() + days);
  return toDateString(date);
}

/// ISO 星期：1=周一 … 7=周日。
export function isoWeekday(value: string): number {
  const day = parseDateString(value).getDay();
  return day === 0 ? 7 : day;
}

export function mondayOf(value: string): string {
  return addDays(value, -(isoWeekday(value) - 1));
}

export const WEEKDAY_LABELS = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];

export function weekdayLabel(value: string): string {
  return WEEKDAY_LABELS[isoWeekday(value) - 1] ?? "";
}

/// 明天此时（本地时间）ISO 字符串，用于任务顺延一天。
export function tomorrowDueAt(): string {
  const date = new Date();
  date.setDate(date.getDate() + 1);
  return date.toISOString();
}
