// `tauri build` refuses to run when a Tauri crate and its npm package are on
// different minors. This is the same comparison, without compiling anything.
import { readFile } from 'node:fs/promises';

/**
 * @param {string} version - a semver version
 * @returns {string} its `major.minor`
 */
const minorOf = (version) => version.split('.').slice(0, 2).join('.');

/**
 * @param {string} lock - contents of Cargo.lock
 * @param {string} crate - crate name
 * @returns {string | undefined} the locked version of the crate
 */
const lockedCrateVersion = (lock, crate) =>
  lock.match(new RegExp(`name = "${crate}"\\nversion = "([^"]+)"`))?.[1];

/**
 * @param {string} name - npm package name
 * @returns {Promise<string>} the installed version
 */
const installedVersion = async (name) =>
  JSON.parse(await readFile(`node_modules/${name}/package.json`, 'utf8')).version;

const lock = await readFile('src-tauri/Cargo.lock', 'utf8');
const { dependencies } = JSON.parse(await readFile('package.json', 'utf8'));

let mismatched = false;
for (const name of Object.keys(dependencies)) {
  const pair = name.match(/^@tauri-apps\/(api|plugin-.+)$/);
  if (!pair) continue;
  const crate = pair[1] === 'api' ? 'tauri' : `tauri-${pair[1]}`;
  const crateVersion = lockedCrateVersion(lock, crate);
  if (!crateVersion) continue;
  const npmVersion = await installedVersion(name);
  const ok = minorOf(crateVersion) === minorOf(npmVersion);
  console.log(`${ok ? 'ok      ' : 'MISMATCH'} ${crate} ${crateVersion} : ${name} ${npmVersion}`);
  if (!ok) mismatched = true;
}

if (mismatched) {
  console.error('[check-tauri-versions] crate and npm package must be on the same major.minor');
  process.exit(1);
}
