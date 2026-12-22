import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {resolve} from 'node:path';

const defaults=JSON.parse(readFileSync(new URL('./defaults.json',import.meta.url),'utf8'));

// Deployment settings are supplied by the service manager. Keep the public
// listener in the HTTPS reverse proxy, even when the Node port is customized.
export function settings(env){
  const port=env.PORT ?? String(defaults.port);
  const host=env.NEWPC_BIND ?? defaults.host;
  const adminUser=env.ADMIN_USER ?? defaults.adminUser;
  const repo=env.NEWPC_RELEASE_REPO || '';
  if(!/^[1-9][0-9]{0,4}$/.test(port)||Number(port)>65535)throw Error('Invalid PORT');
  if(!['127.0.0.1','::1'].includes(host))throw Error('NEWPC_BIND must use loopback');
  if(!/^[A-Za-z0-9_.-]{1,64}$/.test(adminUser))throw Error('Invalid ADMIN_USER');
  if(repo&&!/^[A-Za-z0-9-]+\/[A-Za-z0-9_-][A-Za-z0-9_.-]*$/.test(repo))throw Error('Invalid NEWPC_RELEASE_REPO');
  return Object.freeze({
    port:Number(port),host,adminUser,repo,
    dataDir:resolve(env.DATA_DIR || fileURLToPath(new URL(defaults.dataDir,import.meta.url))),
    releaseFile:env.NEWPC_RELEASE_FILE || '',
  });
}
export const config=settings(process.env);
