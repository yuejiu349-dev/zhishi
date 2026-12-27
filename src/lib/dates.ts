/**
 * 日期工具：全部按本地日历日（YYYY-MM-DD 字符串）计算，不经过 UTC 午夜，
 * 避免东八区"前一天 16:00"之类的偏移。周次口径与后端一致：
 * 学期开始日期所在的那一周算第 1 周，周一为一周的第一天。
 */

export const WEEKDAY_LABELS = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"] as const;

/** 各节次的默认起止时间，只作为新建课程时的输入默认值，实际时间按课程保存。 */
export const DEFAULT_SLOT_TIMES: Readonly<Record<number, [string, string]>> = {
  1: ["08:00", "08:45"],
  2: ["08:55", "09:40"],
  3: ["10:10", "10:55"],
  4: ["11:05", "11:50"],
  5: ["14:00", "14:45"],
  6: ["14:55", "15:40"],
  7: ["16:00", "16:45"],
  8: ["16:55", "17:40"],
};

export function ymdToDays(value: string): number {
  const year = Number(value.slice(0, 4));
  const month = Number(value.slice(5, 7));
  const day = Number(value.slice(8, 10));
  const adjusted = month <= 2 ? year - 1 : year;
  const era = Math.floor(adjusted / 400);
  const yearOfEra = adjusted - era * 400;
  const monthIndex = month > 2 ? month - 3 : month + 9;
  const dayOfYear = Math.floor((153 * monthIndex + 2) / 5) + day - 1;
  const dayOfEra = yearOfEra * 365 + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100) + dayOfYear;
  return era * 146097 + dayOfEra - 719468;
}

export function daysToYmd(days: number): string {
  const z = days + 719468;
  const era = Math.floor(z / 146097);
  const dayOfEra = z - era * 146097;
  const yearOfEra = Math.floor((dayOfEra - Math.floor(dayOfEra / 1460) + Math.floor(dayOfEra / 36524) - Math.floor(dayOfEra / 146096)) / 365);
  let year = yearOfEra + era * 400;
  const dayOfYear = dayOfEra - (365 * yearOfEra + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100));
  const monthPrime = Math.floor((5 * dayOfYear + 2) / 153);
  const day = dayOfYear - Math.floor((153 * monthPrime + 2) / 5) + 1;
  const month = monthPrime < 10 ? monthPrime + 3 : monthPrime - 9;
  if (month <= 2) year += 1;
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

/** 1=周一 … 7=周日。 */
export function weekdayOf(ymd: string): number {
  return (((ymdToDays(ymd) + 3) % 7) + 7) % 7 + 1;
}

export function addDays(ymd: string, count: number): string {
  return daysToYmd(ymdToDays(ymd) + count);
}

export function mondayOf(ymd: string): string {
  return addDays(ymd, 1 - weekdayOf(ymd));
}

export function todayYmd(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
}

/** 学期内第几周（学期开始日期所在周为第 1 周）。 */
export function weekIndexOf(ymd: string, semesterStart: string): number {
  return Math.floor(ymdToDays(mondayOf(ymd)) - ymdToDays(mondayOf(semesterStart))) / 7 + 1;
}

/** 2026-11-27 → "11月27日 周五" */
export function formatYmd(ymd: string): string {
  const month = Number(ymd.slice(5, 7));
  const day = Number(ymd.slice(8, 10));
  return `${month}月${day}日 ${WEEKDAY_LABELS[weekdayOf(ymd) - 1]}`;
}

/** ISO 时间 → "11-27 14:05"。 */
export function formatTime(iso: string | null | undefined): string {
  if (!iso) return "";
  return iso.length >= 16 ? `${iso.slice(5, 10)} ${iso.slice(11, 16)}` : iso;
}

export function shiftTime(time: string, minutes: number): string {
  const [hour, minute] = time.split(":").map(Number);
  if (!Number.isFinite(hour) || !Number.isFinite(minute)) return time;
  const total = hour * 60 + minute + minutes;
  return `${String(Math.floor(total / 60)).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
}

export function durationMinutes(start: string | null, end: string | null): number {
  if (!start || !end) return 45;
  const parse = (text: string) => {
    const [hour, minute] = text.split(":").map(Number);
    return Number.isFinite(hour) && Number.isFinite(minute) ? hour * 60 + minute : NaN;
  };
  const value = parse(end) - parse(start);
  return Number.isFinite(value) && value > 0 ? value : 45;
}
