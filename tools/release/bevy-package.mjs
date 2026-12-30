import { execFileSync } from 'node:child_process';
import { constants } from 'node:fs';
import {
  access, copyFile, cp, link, lstat, mkdir, mkdtemp, readFile, readdir, realpath, rm, stat, writeFile,
} from 'node:fs/promises';
import { basename, dirname, join, resolve } from 'node:path';
import { checkModelLibrary, checkNativeBuildings } from '../assets/bevy-model-library.mjs';

const [binary, models, archive, ...extra] = process.argv.slice(2);
if (!binary || !models || !archive?.endsWith('.tar.gz') || extra.length) {
  console.error('Usage: node tools/release/bevy-package.mjs EXECUTABLE MODEL_LIBRARY OUTPUT.tar.gz');
  process.exit(1);
}

const licenseDirectory = new URL('../../crates/flanders-bevy/fonts/', import.meta.url);
const output = resolve(archive);
const name = binary.toLowerCase().endsWith('.exe') ? 'flanders-bevy.exe' : 'flanders-bevy';

async function stageFile(source, target) {
  const file = await realpath(source);
  try {
    await link(file, target);
  } catch (error) {
    if (!['EXDEV', 'EPERM', 'EOPNOTSUPP', 'ENOSYS'].includes(error.code)) throw error;
    await copyFile(file, target, constants.COPYFILE_EXCL);
  }
}

try {
  const existing = await lstat(output).catch(error => {
    if (error.code !== 'ENOENT') throw error;
    return null;
  });
  if (existing) throw new Error(`The archive already exists at ${output}`);
  if (!(await stat(binary)).isFile()) throw new Error('Expected a native executable');
  if (process.platform !== 'win32' && name !== 'flanders-bevy.exe') await access(binary, constants.X_OK);
  // Windows players open the launcher, which starts the game without a command window.
  const launcher = name === 'flanders-bevy.exe' ? join(dirname(resolve(binary)), 'flanders.exe') : null;
  if (launcher && !(await stat(launcher).then(entry => entry.isFile(), () => false))) {
    throw new Error(`Expected the launcher beside the game at ${launcher}`);
  }
  checkModelLibrary(await readFile(models));
  const directory = await mkdtemp(join(dirname(output), '.flanders-package-'));
  try {
    // (the folder that every version of the updater looks for)
    const payload = join(directory, 'Flanders');
    await mkdir(join(payload, 'assets'), { recursive: true });
    await mkdir(join(payload, 'licenses'));
    await Promise.all([
      stageFile(binary, join(payload, name)),
      stageFile(models, join(payload, 'assets', 'flanders-models.glb')),
      writeFile(join(payload, 'Start Belfry.txt'), [
        'Extract the whole folder before starting the game.',
        `Run ${launcher ? 'Belfry.exe' : name} to open your local village.`,
        'The assets folder must stay beside the executable.',
        'Press F1 in the game to open the glossary.',
        '',
      ].join('\n')),
    ]);
    if (launcher) {
      await stageFile(launcher, join(payload, 'Belfry.exe'));
      // Its name before the game was called Belfry: the shortcuts of an older copy open that one.
      await stageFile(launcher, join(payload, 'Flanders.exe'));
    }
    const nativeKit = join(dirname(resolve(models)), 'flanders-buildings.glb');
    if (await stat(nativeKit).then(entry => entry.isFile(), () => false)) {
      checkNativeBuildings(await readFile(nativeKit));
      await stageFile(nativeKit, join(payload, 'assets', 'flanders-buildings.glb'));
    }
    // Release packages update themselves (crates/flanders-bevy/src/update.rs): the release
    // workflow names the version and platform; a local package has neither and stays as it is.
    const { FLANDERS_VERSION: version, FLANDERS_PLATFORM: platform } = process.env;
    if (version && platform) {
      await writeFile(join(payload, 'install.json'), JSON.stringify({ version, platform }) + '\n');
    }
    // The photo texture sets from bevy-textures.mjs, when they sit beside the model library.
    for (const folder of ['textures', 'scenery', 'vegetation', 'people', 'fx']) {
      const source = join(dirname(resolve(models)), folder);
      if (await stat(source).then(entry => entry.isDirectory(), () => false)) {
        await cp(source, join(payload, 'assets', folder), {
          recursive: true,
          dereference: true,
          filter: entry => !entry.endsWith('.part'),
        });
      }
    }
    for (const license of await readdir(licenseDirectory)) {
      if (license.endsWith('-OFL.txt')) {
        await copyFile(new URL(license, licenseDirectory), join(payload, 'licenses', license));
      }
    }
    await copyFile(new URL('../../LICENSE', import.meta.url), join(payload, 'licenses', 'Belfry.txt'));
    // Tells the game which asset pack this is (asset_pack.rs), when it is a published one.
    const stamp = join(dirname(resolve(models)), '.pack-sha256');
    if (await stat(stamp).then(entry => entry.isFile(), () => false)) {
      await copyFile(stamp, join(payload, 'assets', '.pack-sha256'));
    }
    const archiveFile = join(directory, basename(output));
    // (Git's tar takes the colon of a drive for the name of another computer: use that of Windows itself)
    const tar = process.platform === 'win32' ? join(process.env.SystemRoot, 'System32', 'tar.exe') : 'tar';
    execFileSync(tar, ['-czf', archiveFile, '-C', directory, 'Flanders'], { stdio: 'inherit', env: { ...process.env, COPYFILE_DISABLE: '1' } });
    await stageFile(archiveFile, output);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
  console.log(output);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
