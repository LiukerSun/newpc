import assert from 'node:assert/strict';
import {mkdtempSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {randomUUID,createHash} from 'node:crypto';
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
const dir=mkdtempSync(join(tmpdir(),'newpc-'));
const packaged=process.argv.includes('--package');
if(packaged) execFileSync('tar',['-xzf','NewPC-server.tar.gz','-C',dir]);
const password=randomUUID();
const user='fixture-maintainer';
const child=spawn(process.execPath,['server/server.mjs'],{
  cwd:packaged?dir:process.cwd(),
  env:{...process.env,NEWPC_BIND:'127.0.0.1',NEWPC_RELEASE_REPO:'',NEWPC_RELEASE_FILE:join(dir,'mirror.json'),NEWPC_RELEASE_TOKEN:'',ADMIN_USER:user,ADMIN_PASSWORD:password,ADMIN_SCRYPT:'',PORT:18987,DATA_DIR:join(dir,'data')},
  stdio:'inherit'
});
const get=(p,opts)=>fetch('http://127.0.0.1:18987/'+p,opts);
try {
  let r;
  for(let i=0;i<40&&!r;i++){
    await new Promise(ok=>setTimeout(ok,100));
    try{r=await get('apps.json');}catch{}
  }
  assert.equal((await get('admin')).status,401);
  const headers={Authorization:'Basic '+Buffer.from(user+':'+password).toString('base64'),'X-NewPC':'1','If-Match':r.headers.get('etag')};
  assert.equal((await get('admin',{headers:{Authorization:'Basic '+Buffer.from('admin:'+password).toString('base64')}})).status,401);
  const post=(p,body)=>get('admin/'+p,{method:'POST',body,headers});
  assert.equal((await get('admin',{headers})).status,200);
  const script=await get('admin.js',{headers});
  assert.equal(script.status,200);
  assert.match(script.headers.get('content-type'),/javascript/);
  writeFileSync(join(dir,'data','winget.json'),JSON.stringify([
    {id:'Other.CC-Switch-Remote',name:'CC Switch Remote'},
    {id:'farion1231.CC-Switch',name:'CC Switch',moniker:'ccswitch'},
    {id:'Microsoft.VisualStudioCode',name:'Visual Studio Code',moniker:'vscode'}
  ]));
  const search=q=>get('admin/winget?q='+encodeURIComponent(q),{headers});
  assert.equal((await get('admin/winget?q=cc')).status,401);
  assert.equal((await search(' ')).status,400);
  for(const q of ['CC Switch','cc-switch','farion1231.CC-Switch']){
    assert.equal((await (await search(q)).json()).items[0].id,'farion1231.CC-Switch');
  }
  assert.equal((await (await search('vscode')).json()).items[0].id,'Microsoft.VisualStudioCode');
  assert.equal((await (await search('no-such-app')).json()).total,0);
  const items=await r.json();
  assert.equal(items.length,7);
  const data='test fixture';
  const digest=createHash('sha256').update(data).digest('hex');
  const {file}=await (await post('upload/exe',data)).json();
  assert.equal(file,digest+'.exe');
  items[0].file=file;
  const msix=await (await post('upload/msix',data)).json();
  assert.equal(msix.file,digest+'.msix');
  items.push({id:'OpenAI.ChatGPT',name:'Codex',file:msix.file,selected:true});
  assert.equal((await post('save','[{"name":"X","id":"--bad"}]')).status,400);
  assert.equal((await post('save',JSON.stringify(items))).status,200);
  assert.equal((await post('save','[]')).status,409);
  assert.equal((await (await get('apps.json')).json())[0].sha256,digest);
  assert.equal(await (await get('files/'+file)).text(),data);
  assert.equal((await get('NewPC.exe')).status,200);
  assert.equal((await get('NewPCSetup.exe')).status,200);
  assert.equal((await get('release.json')).status,503);
  assert.equal((await (await get('apps.json')).json()).length,7);
  assert.equal((await (await get('apps-v2.json')).json()).at(-1).file,msix.file);
  assert.equal(await (await get('files/'+msix.file)).text(),data);
  const bytes=Buffer.from('MZ-new-mirror');
  const tag='v3.6.0-build.9.1';
  const mirror={tag,size:bytes.length,bytes:bytes.toString('base64'),
    digest:'sha256:'+createHash('sha256').update(bytes).digest('hex')};
  writeFileSync(join(dir,'mirror.json'),JSON.stringify(mirror));
  assert.equal((await (await get('release.json')).json()).tag,tag);
  for(const name of ['NewPC.exe','NewPCSetup.exe']){
    assert.deepEqual(Buffer.from(await (await get(name)).arrayBuffer()),bytes);
  }
  mirror.bytes=Buffer.from('MZ-bad-mirror').toString('base64');
  writeFileSync(join(dir,'mirror.json'),JSON.stringify(mirror));
  assert.equal((await get('release.json')).status,503);
  console.log('Server tests passed');
} finally {
  if(child.exitCode===null){child.kill();await once(child,'exit');}
  rmSync(dir,{recursive:true,force:true});
}
