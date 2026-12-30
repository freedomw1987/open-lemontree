import { useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { focusBarcode } from "../barcodeFocus";

/** Dialog 必須脫離 data-app-main；卸載時明確還焦，唔再依賴 rAF 碰巧晚於 click。 */
export function BodyPortal({ children }: { children: ReactNode }) {
  useEffect(() => () => { focusBarcode(); }, []);
  return createPortal(children, document.body);
}
