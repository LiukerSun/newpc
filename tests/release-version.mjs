import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';

const prepare=fileURLToPath(new URL('../.github/scripts/prepare-release.mjs',import.meta.url));
const cwd=mkdtempSync(join(tmpdir(),'newpc-version-'));
const manifest=join(cwd,'launcher','Cargo.toml'),lock=join(cwd,'Cargo.lock');
const previous='v3.11.0-build.16.1';
try {
  mkdirSync(join(cwd,'launcher','src'),{recursive:true});
  writeFileSync(join(cwd,'Cargo.toml'),'[workspace]\nmembers = ["launcher"]\nresolver = "2"\n');
  writeFileSync(join(cwd,'launcher','src','main.rs'),'fn main() {}');
  function check(source,tags,expected,{event='push',run='17',attempt='1'}={}){
    // A hand-edited manifest may still have the previous version in Cargo.lock.
    const toml='[package]\r\nname = "newpc"\r\nversion = "'+source+'"\r\nedition = "2021"\r\n';
    const original='version = 4\r\n\r\n[[package]]\r\nname = "newpc"\r\nversion = "3.11.0"\r\n\r\n[[package]]\r\nname = "other"\r\nversion = "3.11.0"\r\n';
    writeFileSync(manifest,toml);
    writeFileSync(lock,original);
    const result=spawnSync(process.execPath,[prepare],{
      cwd,input:tags.join('\r\n')+'\r\n',encoding:'utf8',
      env:{...process.env,GITHUB_REF:'refs/heads/main',GITHUB_EVENT_NAME:event,
        GITHUB_RUN_NUMBER:run,GITHUB_RUN_ATTEMPT:attempt},
    });
    assert.equal(result.status,expected?0:1,result.stderr);
    assert.equal(readFileSync(manifest,'utf8'),expected?toml.replace(source,expected):toml);
    assert.equal(readFileSync(lock,'utf8'),expected?original.replace('3.11.0',expected):original);
  }
  check('3.11.0',[],'3.11.0');
  check('3.11.0',[previous],'3.11.1');
  check('3.11.0',[previous,'v3.11.1-build.17.1'],'3.11.2',{run:'18'});
  check('3.11.0',['v3.11.9-build.19.1','v3.11.10-build.20.1','v9.0.0-rc.1','old'],'3.11.11',{run:'21'});
  check('3.11.5',[previous],'3.11.5');
  check('3.12.0',[previous],'3.12.0');
  check('4.0.0',[previous],'4.0.0');
  check('3.11.0',[previous],'3.11.1',{attempt:'2'});
  check('3.11.0',[previous,'v3.11.1-build.17.1'],'3.11.1',{attempt:'2'});
  check('3.11.0',['v3.11.2-build.18.1'],'3.11.2',{event:'workflow_dispatch',run:'19'});
  check('3.11.0',['v3.11.65535-build.16.1'],null);
  console.log('Automatic release version tests passed.');
} finally {
  rmSync(cwd,{recursive:true,force:true});
}
