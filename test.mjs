import assert from 'node:assert/strict';
import {mkdtempSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {randomUUID,createHash} from 'node:crypto';
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
const dir=mkdtempSync(join(tmpdir(),'newpc-'));
const password=randomUUID();
const child=spawn(process.execPath,['server.mjs'],{env:{...process.env,ADMIN_PASSWORD:password,PORT:18987,DATA_DIR:dir},stdio:'inherit'});
const get=(p,opts)=>fetch('http://127.0.0.1:18987/'+p,opts);
try {
  let r;
  for(let i=0;i<40&&!r;i++){
    await new Promise(ok=>setTimeout(ok,100));
    try{r=await get('apps.json');}catch{}
  }
  assert.equal((await get('admin')).status,401);
  const headers={Authorization:'Basic '+Buffer.from('admin:'+password).toString('base64'),'X-NewPC':'1','If-Match':r.headers.get('etag')};
  const post=(p,body)=>get('admin/'+p,{method:'POST',body,headers});
  assert.equal((await get('admin',{headers})).status,200);
  const items=await r.json();
  assert.equal(items.length,7);
  const data='test fixture';
  const digest=createHash('sha256').update(data).digest('hex');
  const {file}=await (await post('upload/exe',data)).json();
  assert.equal(file,digest+'.exe');
  items[0].file=file;
  assert.equal((await post('save','[{"name":"X","id":"--bad"}]')).status,400);
  assert.equal((await post('save',JSON.stringify(items))).status,200);
  assert.equal((await post('save','[]')).status,409);
  assert.equal((await (await get('apps.json')).json())[0].sha256,digest);
  assert.equal(await (await get('files/'+file)).text(),data);
  assert.equal((await get('NewPC.exe')).status,200);
  if(process.platform==='win32') execFileSync('./ClientTest.exe',[],{stdio:'inherit'});
  console.log('Server tests passed');
} finally {
  if(child.exitCode===null){child.kill();await once(child,'exit');}
  rmSync(dir,{recursive:true,force:true});
}
