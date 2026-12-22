// Only the Actions checkout is changed. Cargo supplies the same version to the
// launcher, Windows resources, uninstaller and release packaging.
import {execFileSync} from 'node:child_process';
import {readFileSync,writeFileSync} from 'node:fs';
import {relative,resolve} from 'node:path';

const {GITHUB_EVENT_NAME:event,GITHUB_RUN_NUMBER:run}=process.env;
if(process.env.GITHUB_REF!=='refs/heads/main'||!['push','workflow_dispatch'].includes(event)||!/^[1-9]\d*$/.test(run)){
  throw Error('Expected a main branch release run');
}
const manifest=resolve('launcher/Cargo.toml');
const metadata=JSON.parse(execFileSync('cargo',['metadata','--no-deps','--locked','--format-version','1']));
const pkg=metadata.packages.find(p=>p.name==='newpc'&&!relative(p.manifest_path,manifest));
if(!pkg||!/^\d+\.\d+\.\d+$/.test(pkg.version))throw Error('Expected a stable NewPC version in launcher/Cargo.toml');

function compare([a,b,c],[x,y,z]){
  return a-x||b-y||c-z;
}

// The workflow supplies published, non-prerelease tags from every page.
// A failed build has no release, so retrying it does not consume a patch.
let latest;
let publishedRun=false;
for(const tag of readFileSync(0,'utf8').split(/\r?\n/)){
  const match=/^v(\d+\.\d+\.\d+)(?:-build\.(\d+)\.\d+)?$/.exec(tag);
  if(!match)continue;
  const version=match[1].split('.').map(Number);
  if(!latest||compare(version,latest)>0)latest=version;
  if(match[2]===run)publishedRun=true;
}
let selected=pkg.version.split('.').map(Number);
if(latest&&compare(selected,latest)<=0){
  selected=[...latest];
  if(event==='push'&&!publishedRun)selected[2]++;
}
if(selected.some(n=>n>65535))throw Error('Version exceeds Windows version limits. Set a higher minor or major version.');
const version=selected.join('.');

// Keep the dependency graph locked. A maintainer may have edited just the
// manifest, so the old lockfile version need not equal pkg.version.
const source=readFileSync(manifest,'utf8');
const lock=readFileSync('Cargo.lock','utf8');
const field=/^([ \t]*version[ \t]*=[ \t]*["'])(\d+\.\d+\.\d+)(["'])/m;
const entry=/^(name = "newpc"\r?\nversion = ")([^"]+)(")/m;
if(source.match(field)?.[2]!==pkg.version||!entry.test(lock))throw Error('Cannot locate the NewPC package version');
const replace=(_,prefix,old,suffix)=>prefix+version+suffix;
writeFileSync(manifest,source.replace(field,replace));
writeFileSync('Cargo.lock',lock.replace(entry,replace));
console.log('NewPC version',version,'(manifest',pkg.version,'latest release',latest?.join('.')??'none',')');
