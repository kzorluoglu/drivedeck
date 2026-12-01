#!/usr/bin/env node
// Builds the app catalog (index.json) that the DriveDeck store reads.
//
//   GITHUB_TOKEN=... node registry/build.mjs out/index.json     all public repos with topic drivedeck-app
//   node registry/build.mjs --local examples out/index.json      apps from local folders, file:// URLs
//
// A repo is listed when it has the topic "drivedeck-app", a drivedeck.json at the root of its latest
// release tag and a release asset: app.zip for web apps, app-<os>-<arch>.zip for native apps (for
// example app-linux-aarch64.zip, one per platform). Stars and description come from GitHub, the
// checksums are computed here so the car can verify the download.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { tmpdir } from 'node:os';

const TOPIC = 'drivedeck-app';
const ASSET = 'app.zip';
const ID_PATTERN = /^[a-z0-9][a-z0-9.-]{2,63}$/;
const KNOWN_PERMISSIONS = ['vehicle', 'location', 'speech'];
const NATIVE_ASSET = /^app-([a-z0-9_]+-[a-z0-9_]+)\.zip$/;
const SIZE_CLASSES = ['regular', 'split', 'full'];

const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

function validManifest(manifest, source) {
  const problems = [];
  if (!ID_PATTERN.test(manifest.id || '') || manifest.id.includes('..')) problems.push('id');
  if (!manifest.name) problems.push('name');
  if (!manifest.version) problems.push('version');
  const unknown = (manifest.permissions || []).filter((p) => !KNOWN_PERMISSIONS.includes(p));
  if (unknown.length) problems.push(`unknown permissions ${unknown.join(', ')}`);
  if (manifest.type && !['web', 'native'].includes(manifest.type)) problems.push('type');
  if (manifest.type === 'native' && !manifest.exec) problems.push('exec');
  const badSizes = (manifest.sizeClasses || []).filter((c) => !SIZE_CLASSES.includes(c));
  if (badSizes.length) problems.push(`unknown size classes ${badSizes.join(', ')}`);
  if (problems.length) {
    console.warn(`skip ${source}: drivedeck.json has problems with ${problems.join(', ')}`);
    return false;
  }
  return true;
}

function entryFrom(manifest, extra) {
  return {
    id: manifest.id,
    name: manifest.name,
    version: manifest.version,
    description: manifest.description || '',
    color: manifest.color || null,
    permissions: manifest.permissions || [],
    parkedOnly: Boolean(manifest.parkedOnly),
    type: manifest.type || 'web',
    sizeClasses: manifest.sizeClasses || [],
    ...extra,
  };
}

// GitHub

async function github(path) {
  const headers = { Accept: 'application/vnd.github+json', 'User-Agent': 'drivedeck-registry' };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const response = await fetch(`https://api.github.com${path}`, { headers });
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return response.json();
}

async function download(url) {
  const response = await fetch(url, { headers: { 'User-Agent': 'drivedeck-registry' } });
  if (!response.ok) throw new Error(`${url}: ${response.status}`);
  return Buffer.from(await response.arrayBuffer());
}

async function fromGitHub() {
  const repos = [];
  for (let page = 1; page <= 10; page++) {
    const result = await github(`/search/repositories?q=topic:${TOPIC}&per_page=100&page=${page}`);
    repos.push(...result.items);
    if (result.items.length < 100) break;
  }

  // Oldest repo wins an id, so nobody can take over an existing app by copying its id.
  repos.sort((a, b) => a.created_at.localeCompare(b.created_at));
  const apps = new Map();
  for (const repo of repos) {
    if (repo.archived || repo.fork) continue;
    try {
      const release = await github(`/repos/${repo.full_name}/releases/latest`);
      const raw = `https://raw.githubusercontent.com/${repo.full_name}/${release.tag_name}`;
      const manifest = JSON.parse((await download(`${raw}/drivedeck.json`)).toString('utf8'));
      if (!validManifest(manifest, repo.full_name)) continue;
      if (apps.has(manifest.id)) {
        console.warn(`skip ${repo.full_name}: id ${manifest.id} already used by ${apps.get(manifest.id).repo}`);
        continue;
      }
      let files;
      if (manifest.type === 'native') {
        const downloads = {};
        for (const asset of release.assets) {
          const match = NATIVE_ASSET.exec(asset.name);
          if (!match) continue;
          const zip = await download(asset.browser_download_url);
          downloads[match[1]] = { url: asset.browser_download_url, sha256: sha256(zip) };
        }
        if (!Object.keys(downloads).length) {
          console.warn(`skip ${repo.full_name}: native app without app-<os>-<arch>.zip in ${release.tag_name}`);
          continue;
        }
        files = { downloads };
      } else {
        const asset = release.assets.find((a) => a.name === ASSET);
        if (!asset) {
          console.warn(`skip ${repo.full_name}: release ${release.tag_name} has no ${ASSET}`);
          continue;
        }
        files = { download: asset.browser_download_url, sha256: sha256(await download(asset.browser_download_url)) };
      }
      apps.set(
        manifest.id,
        entryFrom(manifest, {
          description: manifest.description || repo.description || '',
          author: repo.owner.login,
          repo: repo.full_name,
          url: repo.html_url,
          stars: repo.stargazers_count,
          ...files,
          icon: manifest.icon ? `${raw}/${manifest.icon}` : null,
          updated: release.published_at,
        }),
      );
      console.log(`ok   ${repo.full_name} ${manifest.id} ${manifest.version}`);
    } catch (e) {
      console.warn(`skip ${repo.full_name}: ${e.message}`);
    }
  }
  return [...apps.values()];
}

// Local folders, for development: zips every folder with a drivedeck.json. A native app needs its
// built binary in the folder (at the path of "exec"), it is listed for --platform (default: this
// machine, e.g. linux-aarch64).

function dataUrl(file) {
  const types = { svg: 'image/svg+xml', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp' };
  const type = types[file.split('.').pop().toLowerCase()] || 'application/octet-stream';
  return `data:${type};base64,${readFileSync(file).toString('base64')}`;
}

const LOCAL_SKIP = ['src', 'target', 'Cargo.toml', 'Cargo.lock'];

function fromLocal(root, outDir, platform) {
  const apps = [];
  const zips = join(outDir, 'zips');
  mkdirSync(zips, { recursive: true });
  for (const name of readdirSync(root)) {
    const dir = resolve(root, name);
    const manifestPath = join(dir, 'drivedeck.json');
    if (!existsSync(manifestPath)) continue;
    const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
    if (!validManifest(manifest, dir)) continue;
    const native = manifest.type === 'native';
    if (native && !existsSync(join(dir, manifest.exec))) {
      console.warn(`skip ${dir}: build the binary first, ${manifest.exec} is missing`);
      continue;
    }
    const zip = join(zips, `${manifest.id}.zip`);
    const entries = readdirSync(dir).filter((f) => !LOCAL_SKIP.includes(f));
    execFileSync('rm', ['-f', zip]);
    execFileSync('zip', ['-qr', '-X', zip, ...entries], { cwd: dir });
    const file = { url: `file://${zip}`, sha256: sha256(readFileSync(zip)) };
    apps.push(
      entryFrom(manifest, {
        author: 'local',
        stars: 0,
        ...(native ? { downloads: { [platform]: file } } : { download: file.url, sha256: file.sha256 }),
        // the web view does not load file:// images, so the icon is embedded
        icon: manifest.icon ? dataUrl(join(dir, manifest.icon)) : null,
        updated: new Date().toISOString(),
      }),
    );
    console.log(`ok   ${dir} ${manifest.id} ${manifest.version}`);
  }
  return apps;
}

const args = process.argv.slice(2);
const localIndex = args.indexOf('--local');
const localRoot = localIndex >= 0 ? args.splice(localIndex, 2)[1] : null;
const platformIndex = args.indexOf('--platform');
const ARCH = { arm64: 'aarch64', x64: 'x86_64' };
const OS = { darwin: 'macos', linux: 'linux' };
const platform =
  platformIndex >= 0 ? args.splice(platformIndex, 2)[1] : `${OS[process.platform] || process.platform}-${ARCH[process.arch] || process.arch}`;
const out = resolve(args[0] || join(tmpdir(), 'drivedeck-index.json'));
mkdirSync(dirname(out), { recursive: true });

const apps = localRoot ? fromLocal(localRoot, dirname(out), platform) : await fromGitHub();
apps.sort((a, b) => (b.stars || 0) - (a.stars || 0) || a.name.localeCompare(b.name));
writeFileSync(out, `${JSON.stringify({ generated: new Date().toISOString(), apps }, null, 2)}\n`);
console.log(`${apps.length} apps -> ${out}`);
