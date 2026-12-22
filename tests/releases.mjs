import assert from 'node:assert/strict';
import './config.mjs';
import {createHash} from 'node:crypto';
import {mkdtempSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {releases} from '../server/releases.mjs';
import {settings} from '../server/config.mjs';

const dir=mkdtempSync(join(tmpdir(),'newpc-releases-'));
const bytes=Buffer.from('MZ-test');
const asset={id:42,name:'NewPC.exe',size:bytes.length,
  digest:'sha256:'+createHash('sha256').update(bytes).digest('hex')};
const release={tag_name:'v3.5.0-build.8.1',assets:[asset]};
const repo=settings({NEWPC_RELEASE_REPO:'example/catalog'}).repo;
assert.equal(settings({}).adminUser,'admin');
assert.equal(settings({PORT:'3210'}).port,3210);
for(const bad of [{NEWPC_RELEASE_REPO:'../other'},{NEWPC_RELEASE_REPO:'https://remote.invalid/'},
  {ADMIN_USER:'name:extra'},{NEWPC_BIND:'0.0.0.0'},{PORT:'0'},{PORT:'65536'}]){
  assert.throws(()=>settings(bad));
}
let count=0;
async function request(url,{headers}){
  count++;
  assert.ok(url.startsWith('https://api.github.com/repos/example/catalog/releases/'));
  assert.equal(headers.Authorization,'Bearer test');
  if(url.endsWith('/latest')) return Response.json(release);
  assert.ok(url.endsWith('/assets/42'));
  return new Response(bytes);
}
try {
  const latest=releases(dir,repo,'test',request);
  const [a,b]=await Promise.all([latest(),latest()]);
  assert.deepEqual(a.bytes,bytes);
  assert.equal(a,b);
  assert.equal(await latest(),a);
  assert.equal(count,2);
  assert.equal(await releases(dir,repo,'',request)(),undefined);
  asset.digest='sha256:'+'0'.repeat(64);
  assert.deepEqual(await releases(dir,repo,'test',request)(),a);
  assert.deepEqual(await releases(dir,repo,'test',async()=>new Response(null,{status:403}))(),a);
  release.prerelease=true;
  const before=count;
  assert.deepEqual(await releases(dir,repo,'test',request)(),a);
  assert.equal(count,before+1);
  console.log('Release tests passed');
} finally {
  rmSync(dir,{recursive:true,force:true});
}
