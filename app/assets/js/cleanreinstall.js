/**
 * Clean reinstall: delete the client's files (the .lunarcraft folder) so that
 * the next launch downloads everything again from scratch.
 *
 * The accounts and the launcher settings live in the launcher directory
 * (Electron userData), never in the data directory, so they are kept.
 */
const fs = require('fs')
const os = require('os')
const path = require('path')

const DATA_DIR_NAME = '.lunarcraft'
// What the launcher itself creates inside the data directory.
const LAUNCHER_SUBDIRS = ['common', 'instances', 'runtime']
// Record of the files already downloaded (see smartrepair/SmartRepairReceiver.js).
const DOWNLOAD_MANIFEST = 'downloaded-files.json'

const caseInsensitive = process.platform !== 'linux'

function norm(p){
    const r = path.resolve(p)
    return caseInsensitive ? r.toLowerCase() : r
}

function samePath(a, b){
    return norm(a) === norm(b)
}

/** Is `child` the same as, or inside, `parent`? */
function isSameOrInside(child, parent){
    const c = norm(child)
    const p = norm(parent)
    return c === p || c.startsWith(p.endsWith(path.sep) ? p : p + path.sep)
}

/**
 * Work out what to delete.
 *
 * - Data directory named .lunarcraft (the default): the whole folder.
 * - Data directory moved by the player to a folder of their own: only the
 *   folders the launcher creates in it, never the rest of their files.
 *
 * Throws if the folder is one that must never be deleted (a drive root,
 * the user's home folder or one of its parents, the launcher directory).
 */
function planCleanReinstall({ dataDirectory, defaultDataDirectory, launcherDirectory }){
    if(typeof dataDirectory !== 'string' || dataDirectory.trim() === '' || !path.isAbsolute(dataDirectory)){
        throw new Error(`Dossier de données invalide : ${dataDirectory}`)
    }
    const dataDir = path.resolve(dataDirectory)
    const home = os.homedir()

    const forbidden =
        samePath(dataDir, path.parse(dataDir).root)
        || isSameOrInside(home, dataDir)
        || (launcherDirectory != null && isSameOrInside(launcherDirectory, dataDir))
    if(forbidden){
        throw new Error(`Le dossier de données (${dataDir}) ne peut pas être supprimé sans risque.`)
    }

    const wholeFolder = path.basename(dataDir).toLowerCase() === DATA_DIR_NAME
        || (defaultDataDirectory != null && samePath(dataDir, defaultDataDirectory))

    const targets = wholeFolder ? [dataDir] : LAUNCHER_SUBDIRS.map(d => path.join(dataDir, d))
    if(launcherDirectory != null){
        targets.push(path.join(launcherDirectory, DOWNLOAD_MANIFEST))
    }
    return { dataDirectory: dataDir, wholeFolder, targets }
}

/**
 * Delete the planned targets, then recreate an empty data directory.
 *
 * @returns {Promise<{failed: string[]}>} Paths that could not be deleted
 * (usually a file still opened by another program).
 */
async function runCleanReinstall(plan){
    // Electron reads .asar files as folders: turn that off, or a stray .asar
    // in the folder would make the deletion fail.
    const previousNoAsar = process.noAsar
    process.noAsar = true
    const failed = []
    try {
        for(const target of plan.targets){
            try {
                // Retries cover files briefly locked on Windows (antivirus, indexer...).
                await fs.promises.rm(target, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 })
            } catch (_err) {
                // Checked below.
            }
            if(fs.existsSync(target)){
                failed.push(target)
            }
        }
        await fs.promises.mkdir(plan.dataDirectory, { recursive: true })
    } finally {
        process.noAsar = previousNoAsar
    }
    return { failed }
}

module.exports = { planCleanReinstall, runCleanReinstall, isSameOrInside, LAUNCHER_SUBDIRS }
