// jsdom has no showModal; the open attribute keeps dialogs testable there.
export function openModal(dialog: HTMLDialogElement): void {
  if (typeof dialog.showModal === 'function') {
    dialog.showModal();
  } else {
    dialog.setAttribute('open', '');
  }
}

export function closeModal(dialog: HTMLDialogElement): void {
  dialog.close?.();
  dialog.removeAttribute('open');
}
