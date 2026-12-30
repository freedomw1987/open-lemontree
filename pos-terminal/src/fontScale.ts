export type FontScale = "normal" | "large" | "xlarge";
export const FONT_SCALE_KEY = "open-lemontree.font-scale";
const ROOT_SIZES: Record<FontScale, string> = { normal: "17.5px", large: "19.5px", xlarge: "21.5px" };

export function readFontScale(): FontScale {
  try {
    const value = window.localStorage.getItem(FONT_SCALE_KEY);
    return value === "large" || value === "xlarge" ? value : "normal";
  } catch {
    return "normal";
  }
}

export function applyFontScale(scale: FontScale): void {
  document.documentElement.dataset.fontScale = scale;
  // inline root size 令未載入 Tailwind 前都即時生效；全站文字與間距使用 rem。
  document.documentElement.style.fontSize = ROOT_SIZES[scale];
  try {
    window.localStorage.setItem(FONT_SCALE_KEY, scale);
  } catch {
    // 私密模式禁止 storage 時仍保留本次 session 的視覺設定。
  }
}
