export const POS_CHANGED_EVENT = "open-lemontree.pos-changed";

export function notifyPosChanged(): void {
  window.dispatchEvent(new Event(POS_CHANGED_EVENT));
}
