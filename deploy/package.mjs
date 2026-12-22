import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const archive = 'NewPC-server.tar.gz';
// Keep runtime data and local credentials out of the deployment package.
const files = [
  'NewPC.exe', 'README.md',
  'server/config.mjs', 'server/defaults.json',
  'server/server.mjs', 'server/releases.mjs', 'server/auth.mjs', 'server/storage.mjs',
  'server/winget.mjs', 'server/winget.py',
  'server/apps.json', 'server/admin/admin.html', 'server/admin/admin.js',
];
execFileSync('tar', [
  '-czf', archive, ...files,
  '-C', 'deploy', 'newpc.service', 'newpc.location.conf', 'Caddyfile.example',
  'render.mjs','site.example.json','sync-release.py',
], { cwd: root });
const bytes = readFileSync(root + archive);
const template = readFileSync(new URL('deploy-template.sh', import.meta.url), 'utf8');
const script = template.replaceAll('\r', '')
  .replace('__PAYLOAD__', bytes.toString('base64').match(/.{1,76}/g).join('\n'))
  .replace('__DIGEST__', createHash('sha256').update(bytes).digest('hex'));
writeFileSync(root + 'deploy.sh', script, { mode: 0o700 });
console.log('Created NewPC-server.tar.gz and deploy.sh');
