import http from 'node:http';
import {mkdtempSync,writeFileSync,readFileSync,rmSync} from 'node:fs';
import {execFileSync,spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import assert from 'node:assert/strict';

const dir=mkdtempSync(join(tmpdir(),'NewPC-test-'));
const server=http.createServer();
try {
  const output=execFileSync('cargo',['test','--locked','--no-run','--message-format=json'],{encoding:'utf8'});
  const runner=output.trim().split('\n').map(line=>JSON.parse(line)).find(msg=>msg.executable&&msg.profile.test).executable;
  const files=new Map();
  function build(kind){
    const path=join(dir,kind+'.exe');
    execFileSync('rustc',['--edition=2021','--cfg',kind,'tests/fixture.rs','-o',path]);
    const data=readFileSync(path);
    const sha256=createHash('sha256').update(data).digest('hex');
    const file=sha256+'.exe';
    files.set('/files/'+file,data);
    return {file,sha256};
  }
  const plain=build('plain'),inno=build('inno'),nsis=build('nsis');
  const apps=[
    {id:'Example.Inno',...inno},
    {id:'Example.NSIS',...nsis},
    {id:'Google.Chrome',...plain},
    {id:'7zip.7zip',...plain},
    {id:'Example.NotSelected',...inno,selected:false},
  ].map(p=>({name:p.id,selected:true,...p}));
  let corrupt=false;
  server.on('request',(req,res)=>{
    if(req.url==='/apps-v2.json')res.end(JSON.stringify(apps));
    else res.end(corrupt?'different':files.get(req.url));
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  const record=join(dir,'calls.txt');
  // Validate argument recording even when every product is already installed.
  execFileSync(join(dir,'plain.exe'),['/S'],{env:{...process.env,FIXTURE:record}});
  assert.equal(readFileSync(record,'utf8'),'/S\n');
  async function run(flag='--silent',expect='success',root=''){
    const c=spawn(runner,['--ignored','--exact','tests::fixture'],{cwd:dir,windowsHide:true,env:{...process.env,FIXTURE:record,FIXTURE_PORT:String(server.address().port),FIXTURE_FLAG:flag,FIXTURE_EXPECT:expect,FIXTURE_ROOT:root,TEMP:dir,TMP:dir}});
    return (await once(c,'exit'))[0];
  }
  assert.equal(await run('--check'),0);
  const report=readFileSync(join(dir,'NewPC-install.log'),'utf8').split('\n');
  const expected=apps.filter((p,i)=>p.selected&&!report[i].includes('跳过'));
  writeFileSync(record,'');
  assert.equal(await run(),0);
  const calls=readFileSync(record,'utf8').split('\n').filter(Boolean);
  assert.equal(calls.length,expected.length);
  expected.forEach(({id},i)=>{
    if(id==='Google.Chrome')assert.equal(calls[i],'/silent /install');
    else if(id==='Example.Inno')assert(calls[i].includes('/VERYSILENT'));
    else assert.equal(calls[i],'/S');
  });
  apps.splice(0,apps.length,{name:'Unknown',id:'Example.Unknown',selected:true,...plain});
  assert.equal(await run('--silent','failure'),0);
  assert(readFileSync(join(dir,'NewPC-install.log'),'utf8').includes('无法识别'));
  // A corrupt MSI with a unique ID must be rejected before msiexec starts.
  apps.push({name:'NewPC.Test.Invalid',id:'NewPC.Test.Invalid',selected:true,file:plain.sha256+'.msi',sha256:plain.sha256});
  corrupt=true;
  assert.equal(await run('--silent','failure'),0);
  assert(readFileSync(join(dir,'NewPC-install.log'),'utf8').includes('SHA256'));
  assert.equal(readFileSync(record,'utf8').split('\n').filter(Boolean).length,calls.length);
  corrupt=false;
  writeFileSync(record,'');
  apps.splice(0,apps.length,
    {name:'示例 / 软件',id:'Example.Inno',selected:true,...inno},
    {name:'示例 _ 软件',id:'Example.NSIS',selected:true,...nsis});
  const root=join(dir,'My Apps 测试');
  assert.equal(await run('--silent','success',root),0);
  const [first,second]=readFileSync(record,'utf8').split('\n');
  assert(first.endsWith('/DIR='+join(root,'示例 _ 软件')));
  assert.equal(second,'/S /D='+join(root,'示例 _ 软件 (2)'));
  console.log('Silent mode passed. Custom paths verified. Corrupt packages blocked.');
}finally{
  server.close();
  rmSync(dir,{recursive:true,force:true,maxRetries:4});
}
