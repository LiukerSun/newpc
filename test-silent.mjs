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
  writeFileSync(join(dir,'Fixture.cs'),'class Fixture { static void Main(string[] args){ System.IO.File.AppendAllText(System.Environment.GetEnvironmentVariable("FIXTURE"),string.Join(" ",args)+"\\n"); } }');
  execFileSync(join(process.env.WINDIR,'Microsoft.NET','Framework64','v4.0.30319','csc.exe'),['/nologo','Fixture.cs'],{cwd:dir});
  const fixture=readFileSync(join(dir,'Fixture.exe'));
  const sha256=createHash('sha256').update(fixture).digest('hex');
  const apps=['ClashVergeRev.ClashVergeRev','Google.Chrome','Git.Git','Microsoft.VisualStudioCode','7zip.7zip','Other'].map(id=>({name:id,id,file:sha256+'.exe',sha256,selected:id!=='Other'}));
  let corrupt=false;
  server.on('request',(req,res)=>{
    if(req.url==='/apps.json')res.end(JSON.stringify(apps));
    else res.end(corrupt?'different':fixture);
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  const record=join(dir,'calls.txt');
  async function run(flag='--silent'){
    const c=spawn(runner,['--ignored','--exact','tests::fixture'],{cwd:dir,windowsHide:true,env:{...process.env,FIXTURE:record,FIXTURE_PORT:String(server.address().port),FIXTURE_FLAG:flag,FIXTURE_EXPECT:corrupt||flag==='--check'?'failure':'success',TEMP:dir,TMP:dir}});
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
    else if(['Git.Git','Microsoft.VisualStudioCode'].includes(id))assert(calls[i].includes('/VERYSILENT'));
    else assert.equal(calls[i],'/S');
  });
  // A corrupt MSI with a unique ID must be rejected before msiexec starts.
  apps.push({name:'NewPC.Test.Invalid',id:'NewPC.Test.Invalid',selected:true,file:sha256+'.msi',sha256});
  corrupt=true;
  assert.equal(await run(),0);
  assert(readFileSync(join(dir,'NewPC-install.log'),'utf8').includes('SHA256'));
  assert.equal(readFileSync(record,'utf8').split('\n').filter(Boolean).length,calls.length);
  console.log('Silent mode passed. Corrupt packages blocked.');
}finally{
  server.close();
  rmSync(dir,{recursive:true,force:true,maxRetries:4});
}
