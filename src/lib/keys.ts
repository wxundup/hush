const names: Record<string, string> = { Mouse3: 'Middle mouse button', Mouse4: 'Mouse button 4', Mouse5: 'Mouse button 5', ControlLeft: 'Left Ctrl', ControlRight: 'Right Ctrl', ShiftLeft: 'Left Shift', ShiftRight: 'Right Shift', AltLeft: 'Left Alt', AltRight: 'Right Alt', Backquote: '`', CapsLock: 'Caps Lock' };
/** "Ctrl+Shift+KeyM" as a person would write it. */
export const pretty = (k: string) => k.split('+').map((x) => names[x] ?? x.replace(/^Key|^Digit/, '').replace(/^(Numpad|Arrow|Page)(?=.)/, '$1 ')).join(' + ');
