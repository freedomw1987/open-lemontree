export interface UtcInstantRange {
  from?: string;
  to?: string;
}

/** 把終端瀏覽器所見的本地日，換算成兩個都包含界線的 UTC instants。 */
export function localDayUtcRange(localDate: string): UtcInstantRange {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(localDate);
  if (!match) throw new Error("日結日期格式不正確，請重新選擇");
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  // 用本地 Date constructor，而唔係手寫 offset：DST 地區每一日會自動採用正確 offset。
  const from = new Date(0);
  from.setFullYear(year, month - 1, day);
  from.setHours(0, 0, 0, 0);
  const to = new Date(from);
  to.setHours(23, 59, 59, 999);
  const isSelectedDay = (value: Date) => value.getFullYear() === year
    && value.getMonth() === month - 1
    && value.getDate() === day;
  if (!isSelectedDay(from) || !isSelectedDay(to)) {
    throw new Error("所選日期喺終端時區不存在，請重新選擇");
  }
  return { from: from.toISOString(), to: to.toISOString() };
}
