import assert from 'node:assert/strict';
import {execFileSync,spawnSync} from 'node:child_process';
import {randomBytes,scryptSync} from 'node:crypto';
import {mkdtempSync,writeFileSync,readFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';

// Use a distinct process to test both legacy auth and custom usernames without
// importing secrets from the developer's shell into fixture requests.
const auth=new URL('../server/auth.mjs',import.meta.url);
const verify=[
  "import assert from 'node:assert/strict';",
  "import {authorized} from "+JSON.stringify(auth.href)+";",
  "const header=(user,pw)=>'Basic '+Buffer.from(user+':'+pw).toString('base64');",
  "const user=process.env.ADMIN_USER||'admin', pw=process.env.FIXTURE_PASSWORD;",
  "assert(await authorized(header(user,pw)));",
  "assert(!await authorized(header(user,pw+'x')));",
  "assert(!await authorized(header('wrong',pw)));",
].join('\n');
const secret=randomBytes(32).toString('hex');
const salt=randomBytes(16).toString('hex');
const stored=salt+':'+scryptSync(secret,salt,32).toString('hex');
for(const options of [{ADMIN_PASSWORD:secret},{ADMIN_USER:'qa-user',ADMIN_SCRYPT:stored,ADMIN_PASSWORD:'disregard'}]){
  const env={...process.env,ADMIN_PASSWORD:'',ADMIN_SCRYPT:'',NEWPC_RELEASE_REPO:'',FIXTURE_PASSWORD:secret,...options};
  if(!options.ADMIN_USER)delete env.ADMIN_USER;
  execFileSync(process.execPath,['--input-type=module','-e',verify],{env});
}
const dir=mkdtempSync(join(tmpdir(),'newpc-config-'));
try{
  const config=join(dir,'site.local.json');
  const out=join(dir,'rendered');
  const args=['deploy/render.mjs',config,out];
  for(const bad of [
    {site:'example.org; include /etc/passwd'}, {service:'../other'},
    {prefix:'//'}, {port:80000}, {adminUser:'name\nother'},
    {envFile:'/etc/../data.env'}, {appDir:'/opt/../../outside'}, {token:'ignored'},
  ]){
    writeFileSync(config,JSON.stringify({site:'test.example.org',...bad}));
    assert.notEqual(spawnSync(process.execPath,args).status,0);
  }
  const site={site:'test.example.org',prefix:'/custom/path',service:'tools',state:'items',
    port:17896,adminUser:'tester',appDir:'/srv/catalog',envFile:'/etc/custom.env'};
  writeFileSync(config,JSON.stringify(site));
  execFileSync(process.execPath,args);
  const text=name=>readFileSync(join(out,name),'utf8');
  assert.match(text('location.conf'),/\/custom\/path\/[\s\S]*127\.0\.0\.1:17896/);
  assert.match(text('Caddyfile'),/test\.example\.org/);
  const unit=text('tools.service');
  for(const fragment of ['StateDirectory=items','WorkingDirectory=/srv/catalog','Environment=ADMIN_USER=tester','EnvironmentFile=/etc/custom.env','Environment=PORT=17896']){
    assert(unit.includes(fragment));
  }
  assert(!unit.includes('PASSWORD')&&!unit.includes('{{'));
  assert.notEqual(spawnSync(process.execPath,args).status,0);
  console.log('Auth and deployment configuration tests passed.');
}finally{rmSync(dir,{recursive:true,force:true});}
