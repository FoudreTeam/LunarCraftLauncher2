// Protège l'interface contre la modification des objets de base de JavaScript.
// Fait ici et non par Tauri (freezePrototype), qui l'imposerait aussi à la page de connexion Microsoft.
Object.freeze(Object.prototype);
