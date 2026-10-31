/** 只在内存重建前端，核对现有dist逐字节一致及实际模块图；不改写dist或原包。 */
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { readBounded, sha256 } from './verify_npm_provenance.mjs';
import { readReleaseInfo } from './release-info.mjs';

const ROOT = fileURLToPath(new URL('../', import.meta.url));
const requireValue = (value, reason) => { if (!value) throw new Error(reason); };
const slash = value => value.split(path.sep).join('/');

export function relativeFile(name) {
  requireValue(typeof name === 'string' && name.length > 0 && name.length <= 512
    && !name.includes('\\') && !name.includes('\0') && !path.isAbsolute(name)
    && name.split('/').every(part => part && part !== '.' && part !== '..'), 'unsafe_bundle_filename');
  return name;
}

export function moduleIdentity(id, root) {
  requireValue(typeof id === 'string' && id.length > 0 && id.length <= 8192, 'invalid_module_id');
  if (id.includes('\0')) {
    const label = id.replaceAll('\0', '');
    return { kind: 'virtual', id: /^[\w:@/.-]{1,256}$/.test(label) && !label.startsWith('/') && !label.split('/').includes('..')
      ? `virtual:${label}` : `virtual:sha256:${sha256(Buffer.from(id))}` };
  }
  const [file, ...query] = id.split('?');
  requireValue(path.isAbsolute(file), 'relative_module_id');
  const relative = slash(path.relative(root, file));
  relativeFile(relative);
  const parts = relative.split('/');
  const at = parts.lastIndexOf('node_modules');
  const packagePath = at < 0 ? null : parts.slice(0, at + (parts[at + 1]?.startsWith('@') ? 3 : 2)).join('/');
  if (packagePath) {
    requireValue(parts.length > packagePath.split('/').length && !packagePath.endsWith('node_modules'), 'invalid_package_module');
  }
  return { kind: packagePath ? 'npm' : 'project', id: relative,
    ...(query.length ? { querySha256: sha256(Buffer.from(query.join('?'))) } : {}),
    ...(packagePath ? { packagePath } : {}) };
}

export function bundleInventory(result, root) {
  requireValue(!Array.isArray(result) && Array.isArray(result?.output)
    && result.output.length > 0 && result.output.length <= 64, 'unsupported_bundle_output');
  const files = Object.create(null), chunks = [];
  let total = 0, moduleCount = 0;
  for (const entry of result.output) {
    const file = relativeFile(entry?.fileName);
    requireValue(!Object.hasOwn(files, file), 'duplicate_bundle_file');
    const body = entry.type === 'chunk' ? entry.code : entry.type === 'asset' ? entry.source : null;
    requireValue(typeof body === 'string' || body instanceof Uint8Array, 'invalid_bundle_body');
    const bytes = Buffer.from(body);
    total += bytes.length;
    requireValue(bytes.length > 0 && bytes.length <= 16 * 1024 * 1024 && total <= 64 * 1024 * 1024, 'bundle_byte_budget');
    files[file] = { bytes: bytes.length, sha256: sha256(bytes) };
    if (entry.type !== 'chunk') continue;
    requireValue(entry.modules && typeof entry.modules === 'object' && !Array.isArray(entry.modules), 'missing_chunk_modules');
    const modules = Object.entries(entry.modules).map(([id, module]) => {
      requireValue(++moduleCount <= 10000 && Number.isSafeInteger(module?.renderedLength)
        && module.renderedLength >= 0 && module.renderedLength <= 16 * 1024 * 1024, 'invalid_rendered_module');
      return { ...moduleIdentity(id, root), renderedLength: module.renderedLength };
    }).sort((a,b) => (a.id + (a.querySha256 ?? '')).localeCompare(b.id + (b.querySha256 ?? '')));
    requireValue(modules.length > 0, 'empty_chunk_modules');
    chunks.push({ file, modules });
  }
  requireValue(chunks.length > 0, 'missing_javascript_chunk');
  return { files, chunks: chunks.sort((a,b) => a.file.localeCompare(b.file)), moduleCount };
}

function projectFile(root, relative) {
  const file = path.join(root, relativeFile(relative));
  requireValue(fs.realpathSync(file) === file, 'linked_audit_input');
  return file;
}

export function snapshotDist(dist) {
  requireValue(fs.realpathSync(dist) === dist && fs.lstatSync(dist).isDirectory(), 'unsafe_dist_directory');
  const actual = [];
  let entries = 0, total = 0;
  const visit = (folder, depth) => {
    requireValue(depth <= 8, 'dist_depth_budget');
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
      requireValue(++entries <= 128 && actual.length < 64 && !entry.isSymbolicLink(), 'unsafe_dist_entry');
      const file = path.join(folder, entry.name);
      if (entry.isDirectory()) visit(file, depth + 1);
      else { requireValue(entry.isFile(), 'unsafe_dist_entry'); actual.push(slash(path.relative(dist, file))); }
    }
  };
  visit(dist, 0);
  return Object.fromEntries(actual.sort().map(file => {
    const body = readBounded(projectFile(dist, file), 16 * 1024 * 1024);
    total += body.length; requireValue(total <= 64 * 1024 * 1024, 'dist_byte_budget');
    const stat = fs.statSync(path.join(dist,file));
    return [file,{bytes:body.length,sha256:sha256(body),device:stat.dev,inode:stat.ino,mtimeMs:stat.mtimeMs,ctimeMs:stat.ctimeMs}];
  }));
}

export function verifyDist(dist, files) {
  const actual = snapshotDist(dist);
  requireValue(JSON.stringify(Object.keys(actual)) === JSON.stringify(Object.keys(files).sort()), 'dist_file_set_changed');
  for (const [file, expected] of Object.entries(files)) {
    requireValue(actual[file].bytes === expected.bytes && actual[file].sha256 === expected.sha256, 'dist_bytes_differ_from_rebuild');
  }
  return actual;
}

function packageDeclaration(packagePath, root, lock) {
  const raw = readBounded(projectFile(root, `${packagePath}/package.json`), 256 * 1024);
  const manifest = JSON.parse(raw), locked = lock?.packages?.[packagePath];
  const name = packagePath.split('node_modules/').at(-1);
  requireValue(manifest.name === name && typeof manifest.version === 'string' && manifest.version.length <= 128
    && locked?.version === manifest.version, 'package_lock_mismatch');
  return { name, version: manifest.version, packagePath, manifestSha256: sha256(raw) };
}

export function installedPackages(inventory, root, lock) {
  const packagePaths = [...new Set(inventory.chunks.flatMap(chunk => chunk.modules.flatMap(module => module.packagePath ? [module.packagePath] : [])))].sort();
  requireValue(packagePaths.length <= 256, 'package_budget');
  return packagePaths.map(packagePath => {
    const modules = inventory.chunks.flatMap(chunk => chunk.modules.filter(module => module.packagePath === packagePath));
    return { ...packageDeclaration(packagePath,root,lock), moduleEntries: modules.length,
      renderedModuleEntries: modules.filter(module => module.renderedLength > 0).length };
  });
}

export function readBinaryIdentity(binary, version) {
  const body = readBounded(binary, 256 * 1024 * 1024);
  requireValue(body.length >= 20 && body.subarray(0,5).equals(Buffer.from([0x7f,0x45,0x4c,0x46,2])) && body.readUInt16LE(18) === 62
    && body.includes(Buffer.from('ANIMEWALLPAPER_BUILD_INFO_V1'))
    && !['M0_SMOKE_START','ANIMEWALLPAPER_ACCOUNT_WRITE_ENABLED_V1'].some(marker => body.includes(Buffer.from(marker))), 'ordinary_linux_binary_required');
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'animewallpaper-bundle-identity-'));
  try {
    const locations = ['data','cache','config'].map(name => path.join(temporary,name));
    const env = { ...process.env, XDG_DATA_HOME:locations[0], XDG_CACHE_HOME:locations[1], XDG_CONFIG_HOME:locations[2] };
    const output = execFileSync(binary,['--build-info'],{env,encoding:'utf8',timeout:10000,maxBuffer:4096});
    requireValue(locations.every(file => !fs.existsSync(file)), 'identity_started_business_data');
    const identity = JSON.parse(output);
    requireValue(identity && Object.keys(identity).sort().join(',') === 'bytes,protocol,sha256,version'
      && identity.protocol === 'ANIMEWALLPAPER_BUILD_INFO_V1' && identity.version === version
      && identity.sha256 === sha256(body) && identity.bytes === body.length, 'binary_identity_mismatch');
    requireValue(sha256(readBounded(binary,256 * 1024 * 1024)) === identity.sha256, 'binary_changed_during_audit');
    return identity;
  } finally { fs.rmSync(temporary,{recursive:true,force:true}); }
}

/** 绑定本次全部前端输入；拒绝链接及超量目录，读取不触及凭据或运行数据。 */
export function sourceSnapshot(root) {
  const files = ['index.html','package.json','package-lock.json','src-tauri/Cargo.toml','src-tauri/tauri.conf.json',
    'vite.config.ts','scripts/release-info.mjs','scripts/verify_npm_provenance.mjs','scripts/audit_frontend_bundle.mjs'];
  let entries = 0, bytes = 0;
  const visit = (relative, depth) => {
    requireValue(depth <= 8, 'source_depth_budget');
    for (const entry of fs.readdirSync(projectFile(root,relative),{withFileTypes:true})) {
      requireValue(++entries <= 1024 && !entry.isSymbolicLink(), 'unsafe_source_entry');
      const file = relative + '/' + entry.name;
      if (entry.isDirectory()) visit(file,depth+1);
      else { requireValue(entry.isFile(), 'unsafe_source_entry'); files.push(file); }
    }
  };
  visit('src',0);
  return Object.fromEntries(files.sort().map(file => {
    const body = readBounded(projectFile(root,file),4*1024*1024);
    requireValue((bytes += body.length) <= 16*1024*1024, 'source_byte_budget');
    return [file,sha256(body)];
  }));
}

export function parseArguments(args, root = ROOT) {
  const frontendOnly = args.at(-1) === '--frontend-only';
  requireValue(frontendOnly ? args.length === 3 : args.length === 2 || args.length === 4,
    'usage: --output NEW_PROJECT_RUNTIME_DIRECTORY [--binary ORDINARY_BINARY | --frontend-only]');
  if (frontendOnly) args = args.slice(0,-1);
  const options = {};
  for (let i=0; i<args.length; i+=2) {
    requireValue(['--output','--binary'].includes(args[i]) && !Object.hasOwn(options,args[i]) && args[i+1], 'invalid_audit_arguments');
    options[args[i]] = path.resolve(args[i+1]);
  }
  const output = options['--output'];
  requireValue(output && path.dirname(output) === path.join(root,'.tools/runtime')
    && /^frontend-bundle-audit-[a-z0-9-]{1,100}$/.test(path.basename(output)) && !fs.existsSync(output), 'new_dedicated_audit_directory_required');
  requireValue(fs.realpathSync(path.dirname(output)) === path.dirname(output), 'linked_audit_directory');
  if (frontendOnly) return {output,binary:null};
  const binary = options['--binary'] ?? path.join(root,'.tools/target/release/anime-wallpaper');
  const relative = slash(path.relative(root,binary)); relativeFile(relative);
  return {output,binary:projectFile(root,relative)};
}

export async function audit({output,binary}, root = ROOT) {
  const checked = parseArguments(binary === null ? ['--output',output,'--frontend-only'] : ['--output',output,'--binary',binary],root);
  requireValue(checked.binary === binary && checked.output === output, 'unresolved_audit_arguments');
  const hashes = () => sourceSnapshot(root);
  const before = hashes(), info = readReleaseInfo(root);
  const originalDist = snapshotDist(path.join(root,'dist'));
  const identity = binary === null ? null : readBinaryIdentity(binary,info.version);
  const {build} = await import('vite');
  const result = await build({root,build:{write:false,emptyOutDir:false},logLevel:'warn'});
  const inventory = bundleInventory(result,root);
  const currentDist = verifyDist(path.join(root,'dist'),inventory.files);
  requireValue(JSON.stringify(originalDist) === JSON.stringify(currentDist), 'dist_changed_during_audit');
  const lock = JSON.parse(readBounded(projectFile(root,'package-lock.json'),4 * 1024 * 1024));
  const packages = installedPackages(inventory,root,lock);
  requireValue(['svelte','@tauri-apps/api'].every(name => packages.some(item => item.name === name && item.renderedModuleEntries > 0)), 'missing_application_runtime_modules');
  const builder = { node:process.versions.node, packages:['vite','rolldown','@sveltejs/vite-plugin-svelte'].map(name => packageDeclaration(`node_modules/${name}`,root,lock)) };
  requireValue(JSON.stringify(before) === JSON.stringify(hashes()), 'audit_inputs_changed');
  if (identity) requireValue(sha256(readBounded(binary,256 * 1024 * 1024)) === identity.sha256, 'binary_changed_during_audit');
  const report = { schemaVersion:2, verifiedAt:new Date().toISOString(), release:info, binary:identity,
    scopeKind: identity ? 'binary-observation' : 'frontend-only',
    sourceSha256:before, frontend:inventory, packages, builder,
    reproducibleDist:true, distWritten:false, distPreserved:true,
    scope: (identity ? 'Rebuilt module graph and byte-identical existing dist observed with this ordinary Linux build identity; not a cryptographic attestation of embedded assets.'
      : 'Current source/lock/configuration module graph and byte-identical existing dist only; no executable observed, built or bound. Does not apply to earlier or future native packages.')
      + ' Not a complete license/legal determination. Virtual/generated code and native/system libraries require separate review.' };
  const encoded = JSON.stringify(report,null,2)+'\n';
  requireValue(Buffer.byteLength(encoded) <= 4 * 1024 * 1024, 'report_byte_budget');
  requireValue(fs.realpathSync(path.dirname(output)) === path.dirname(output), 'linked_audit_directory');
  fs.mkdirSync(output,{mode:0o700});
  fs.writeFileSync(path.join(output,'report.json'),encoded,{flag:'wx',mode:0o600});
  return report;
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const options = parseArguments(process.argv.slice(2));
    const report = await audit(options);
    console.log(JSON.stringify({report:slash(path.relative(ROOT,path.join(options.output,'report.json'))),files:Object.keys(report.frontend.files).length,packages:report.packages,binarySha256:report.binary?.sha256 ?? null,scopeKind:report.scopeKind}));
  } catch (error) { console.error(`FRONTEND_BUNDLE_REJECTED: ${error.message}`); process.exitCode=1; }
}
