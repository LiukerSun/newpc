import http from 'node:http';
import {mkdtempSync,mkdirSync,copyFileSync,writeFileSync,readFileSync,rmSync,readdirSync} from 'node:fs';
import {execFileSync,spawn,spawnSync} from 'node:child_process';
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
  const exe=readFileSync('NewPC.exe');
  const version=execFileSync(join(process.cwd(),'NewPC.exe'),['--version'],{windowsHide:true,encoding:'utf8'});
  assert.match(version,/^NewPC v\d+\.\d+\.\d+/);
  assert.deepEqual(readFileSync('NewPCSetup.exe'),exe);
  const release={tag:'v9999.0.0-build.1.1',digest:'sha256:'+createHash('sha256').update(exe).digest('hex')};
  server.on('request',(req,res)=>{
    if(req.url==='/apps-v2.json')res.end(JSON.stringify(apps));
    else if(req.url==='/release.json')res.end(JSON.stringify(release));
    else if(req.url==='/NewPC.exe')res.end(corrupt?'corrupt':exe);
    else res.end(corrupt?'different':files.get(req.url));
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  const updateCopy=join(dir,'NewPC-update-fixture.exe');
  copyFileSync(runner,updateCopy);
  for (const expected of ['corrupt','success']) {
    corrupt=expected==='corrupt';
    const child=spawn(updateCopy,['--ignored','--exact','setup::tests::live_update'],{
      windowsHide:true,cwd:dir,stdio:'inherit',
      env:{...process.env,FIXTURE_PORT:String(server.address().port),FIXTURE_EXPECT:expected}
    });
    assert.equal((await once(child,'exit'))[0],0);
    assert.deepEqual(readFileSync(updateCopy),corrupt?readFileSync(runner):exe);
  }
  for(let n=0;n<100 && readdirSync(dir).some(f=>f.endsWith('.old'));n++) {
    await new Promise(resolve=>setTimeout(resolve,100));
  }
  assert(!readdirSync(dir).some(f=>f.endsWith('.old')||f.endsWith('.tmp')));
  console.log('Verified release download, corrupt update refusal, live replacement, restart and cleanup.');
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

  // Run the actual release CLI against a private WindowsApps directory.
  // No inherited PATH, toolchain roots, real winget or catalog are needed.
  const aliases=join(dir,'Microsoft','WindowsApps');
  mkdirSync(aliases,{recursive:true});
  copyFileSync(join(dir,'plain.exe'),join(aliases,'winget.exe'));
  const presets=(...args)=>spawnSync(join(process.cwd(),'NewPC.exe'),args,{
    windowsHide:true,cwd:dir,timeout:10000,
    env:{SystemRoot:process.env.SystemRoot,USERPROFILE:dir,LOCALAPPDATA:dir,
      ProgramFiles:dir,TEMP:dir,TMP:dir,PATH:aliases,FIXTURE:record}
  }).status;
  const log=()=>readFileSync(join(dir,'NewPC-install.log'),'utf8');
  writeFileSync(record,'');
  assert.equal(presets('--check','--dev','all'),0);
  assert.equal(log().trim().split('\n').length,6);
  assert.match(log(),/Rustlang\.Rustup.*GNU.*Rust 官网/);
  assert.match(log(),/GoLang\.Go.*Go 官网/);
  for(const bad of [[],['go,unknown'],['go','--root',root],['all','--dev','go'],
    ['go@'],['go@1.26'],['rust@stable'],['java@--force'],['python@3.13.5,python@3.14.0']]){
    assert.equal(presets('--check','--dev',...bad),2);
  }
  assert.equal(readFileSync(record,'utf8'),'');
  // Never run a real vendor installer. Only exercise --silent for WinGet tools.
  assert.equal(presets('--silent','--dev','Python,node,python'),0);
  const commands=readFileSync(record,'utf8').trim().split('\n');
  assert.equal(commands.length,2);
  assert.match(commands[0],/^install --exact --id Python\.Python\.3\.14 --source winget --silent .*--no-upgrade$/);
  assert.match(commands[1],/^install --exact --id OpenJS\.NodeJS\.LTS .*--no-upgrade$/);
  for(const exe of ['go.exe','gofmt.exe','node.exe','npm.cmd'])writeFileSync(join(aliases,exe),'');
  writeFileSync(record,'');
  assert.equal(presets('--check','--dev','go,rust'),0);
  assert.match(log(),/GoLang\.Go.*跳过/);
  assert.equal(presets('--silent','--dev','node,python,java,dotnet'),0);
  assert.match(log(),/OpenJS\.NodeJS\.LTS.*跳过/);
  assert.deepEqual(readFileSync(record,'utf8').trim().split('\n').map(line=>line.split(' ')[3]),
    ['Python.Python.3.14','Microsoft.OpenJDK.21','Microsoft.DotNet.SDK.10']);
  // These fixtures have multiple versions and no runnable developer tools.
  const createToolFiles=(folder,names)=>{
    mkdirSync(folder,{recursive:true});
    for(const file of names)writeFileSync(join(folder,file),'');
  };
  createToolFiles(join(dir,'Go','bin'),['go.exe','gofmt.exe']);
  writeFileSync(join(dir,'Go','VERSION'),'go1.27.5\ntime 2026-12-01\n');
  for(const v of ['1.98.1','1.100.1']){
    createToolFiles(join(dir,'.rustup','toolchains',v+'-x86_64-pc-windows-gnu','bin'),['rustc.exe','cargo.exe']);
  }
  // Fresh processes must rediscover the JDK without a saved installation
  // target. The Windows package revision differs from java --version.
  const patchedJdk=join(dir,'Microsoft','jdk-17.0.21.103-hotspot');
  createToolFiles(join(patchedJdk,'bin'),['java.exe']);
  writeFileSync(join(patchedJdk,'release'),'IMPLEMENTOR="Microsoft"\r\nJAVA_VERSION="17.0.21.1"\r\nJAVA_RUNTIME_VERSION="17.0.21.1+2-LTS"\r\n');
  writeFileSync(record,'');
  assert.equal(presets('--check','--dev','java'),0);
  assert.match(log(),/缺少 JDK/);
  assert.doesNotMatch(log(),/已安装/);
  createToolFiles(join(patchedJdk,'bin'),['javac.exe']);
  for(const request of ['java@17.0.21.103','java','java@17.0.21.1','java']){
    assert.equal(presets('--check','--dev',request),0);
    assert.match(log(),/已安装 17\.0\.21\.1 · 跳过/);
  }
  for(const request of ['java@17.0.21.102','java@21.0.13.103']){
    assert.equal(presets('--check','--dev',request),0);
    assert.match(log(),/本机 17\.0\.21\.1 · WinGet/);
    assert.doesNotMatch(log(),/跳过/);
  }
  assert.equal(presets('--silent','--dev','java'),0);
  assert.equal(presets('--silent','--dev','java@17.0.21.103'),0);
  assert.equal(readFileSync(record,'utf8'),'');
  const java=join(dir,'Microsoft','jdk-17');
  createToolFiles(join(java,'bin'),['javac.exe']);
  writeFileSync(join(java,'release'),'JAVA_VERSION="17.0.13"\nJAVA_RUNTIME_VERSION="17.0.13+11-LTS"');
  createToolFiles(join(dir,'dotnet'),['dotnet.exe']);
  createToolFiles(join(dir,'dotnet','sdk','8.0.404'),['dotnet.dll']);
  createToolFiles(join(dir,'dotnet','sdk','10.0.100'),['dotnet.dll']);
  writeFileSync(record,'');
  assert.equal(presets('--check','--dev','go@1.26.3,rust@1.98.1,java@17.0.13.11,dotnet@8.0.404'),0);
  assert.match(log(),/GoLang\.Go@1\.26\.3.*本机 1\.27\.5.*Go 官网/);
  assert.match(log(),/Rustlang\.Rustup@1\.98\.1.*已安装 1\.98\.1.*跳过/);
  assert.match(log(),/Microsoft\.OpenJDK\.17@17\.0\.13\.11.*跳过/);
  assert.match(log(),/Microsoft\.DotNet\.SDK\.8@8\.0\.404.*跳过/);
  assert.equal(presets('--check','--dev','go@1.27.5,rust@1.99.0'),0);
  assert.match(log(),/GoLang\.Go@1\.27\.5.*跳过/);
  assert.match(log(),/Rustlang\.Rustup@1\.99\.0.*本机 1\.100\.1/);
  assert.equal(readFileSync(record,'utf8'),'');
  // Fake WinGet exits 0 without installing anything. Exact-version verification
  // must report this as unverified, and must never retry the default version.
  assert.equal(presets('--silent','--dev','python@3.13.5,node@22.12.0,java@17.0.13.11,dotnet@8.0.405'),1);
  const pins=readFileSync(record,'utf8').trim().split('\n');
  assert.equal(pins.length,3);
  assert.match(pins[0],/--id Python\.Python\.3\.13 .*--version 3\.13\.5$/);
  assert.match(pins[1],/--id OpenJS\.NodeJS\.22 .*--version 22\.12\.0$/);
  assert.match(pins[2],/--id Microsoft\.DotNet\.SDK\.8 .*--version 8\.0\.405$/);
  assert.match(log(),/复检未找到目标版本 3\.13\.5/);
  // The NVM 2 fixture is an isolated, fixed executable, not a PATH alias.
  const nvm=join(dir,'Author Software','nvm');
  createToolFiles(join(nvm,'installs','v22.12.0'),['node.exe','npm.cmd']);
  copyFileSync(join(dir,'plain.exe'),join(nvm,'nvm.exe'));
  writeFileSync(record,'');
  assert.equal(presets('--silent','--dev','node@22.12.0'),0);
  assert.match(log(),/已安装 22\.12\.0.*跳过/);
  assert.equal(presets('--silent','--dev','node@20.12.1'),1);
  assert.equal(readFileSync(record,'utf8').trim(),'install version 20.12.1');
  const switchEnv={
    SystemRoot:process.env.SystemRoot,USERPROFILE:dir,LOCALAPPDATA:dir,
    ProgramFiles:dir,TEMP:dir,TMP:dir,PATH:aliases,FIXTURE:record,FIXTURE_MANAGERS:dir
  };
  const switches=()=>execFileSync(runner,['--ignored','--exact','managers::tests::isolated_switches','--nocapture'],
    {env:switchEnv,windowsHide:true,cwd:dir,timeout:15000});
  writeFileSync(record,'');
  switches();
  assert.equal(readFileSync(record,'utf8').trim(),'use 22.12.0 --no-install');
  const classic=join(dir,'nvm');
  switchEnv.LOCALAPPDATA=join(dir,'local');
  switchEnv.NVM_HOME=classic;
  for(const ver of ['v22.12.0','v20.12.1'])createToolFiles(join(classic,ver),['node.exe','npm.cmd']);
  copyFileSync(join(dir,'plain.exe'),join(classic,'nvm.exe'));
  writeFileSync(join(classic,'settings.txt'),'path: '+join(classic,'v22.12.0')+'\n');
  const cargo=join(dir,'.cargo','bin');
  mkdirSync(cargo,{recursive:true});
  copyFileSync(join(dir,'plain.exe'),join(cargo,'rustup.exe'));
  writeFileSync(join(dir,'.rustup','settings.toml'),'default_toolchain = "1.100.1-x86_64-pc-windows-gnu"\n');
  const pyenv=join(dir,'pyenv fixture','pyenv-win');
  switchEnv.PYENV_ROOT=pyenv;
  for(const v of ['3.13.5','3.12.3']){
    const base=join(pyenv,'versions',v);
    createToolFiles(base,['python.exe','python'+v.split('.').slice(0,2).join('')+'.dll']);
    createToolFiles(join(base,'Scripts'),['pip.exe']);
  }
  writeFileSync(join(pyenv,'version'),'3.13.5\n');
  mkdirSync(join(pyenv,'bin'));
  writeFileSync(join(pyenv,'bin','pyenv.bat'),[
    '@echo off',
    '>>"%FIXTURE%" echo %~1 %~2',
    'if "%~1"=="global" (>"%~dp0..\\version" echo %~2)',
    'if "%~2"=="-l" (echo 3.12.3& echo 3.13.5& echo 3.13.5-win32)',
    'exit /b 0'
  ].join('\r\n'));
  writeFileSync(record,'');
  switches();
  assert.deepEqual(readFileSync(record,'utf8').trim().split('\n').map(s=>s.trim()),[
    'use 20.12.1','install -l','global 3.12.3','rehash','default 1.98.1-x86_64-pc-windows-gnu'
  ]);
  console.log('Manager switch tests passed. Verified isolated NVM 1/2, pyenv-win and rustup.');
  console.log('Development presets passed. Verified versions, pins, WinGet, NVM, validation and skip behavior.');
}finally{
  server.close();
  rmSync(dir,{recursive:true,force:true,maxRetries:4});
}
