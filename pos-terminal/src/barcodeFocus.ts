let activeBarcodeInput: HTMLInputElement | null = null;

export function registerBarcodeInput(input: HTMLInputElement): () => void {
  activeBarcodeInput = input;
  return () => { if (activeBarcodeInput === input) activeBarcodeInput = null; };
}

/** 明確回復目前頁面的掃碼框；只有仍連接 DOM 才可聚焦。 */
export function focusBarcode(): boolean {
  if (!activeBarcodeInput?.isConnected) return false;
  activeBarcodeInput.focus();
  return document.activeElement === activeBarcodeInput;
}
