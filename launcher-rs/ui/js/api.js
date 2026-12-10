// Accès au moteur Rust du launcher.

const T = window.__TAURI__;

export const invoke = (cmd, args) => T.core.invoke(cmd, args);
export const listen = (event, cb) => T.event.listen(event, e => cb(e.payload));
export const appWindow = () => T.window.getCurrentWindow();

/** Ouvre le sélecteur de dossier ou de fichier du système. */
export async function pick({ directory = false, title, filters } = {}) {
    const options = { directory, multiple: false, title };
    if (filters) options.filters = filters;
    const res = await invoke('plugin:dialog|open', { options });
    if (!res) return null;
    return typeof res === 'string' ? res : (res.path ?? null);
}

/** Normalise une erreur venant du moteur ({ title, message, code }). */
export function asError(e) {
    if (e && typeof e === 'object' && 'message' in e) {
        return { title: e.title || 'Erreur', message: e.message || '', code: e.code || 'other' };
    }
    return { title: 'Erreur', message: String(e), code: 'other' };
}
