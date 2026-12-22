// Render only public service and reverse-proxy settings. Never load the
// service's credentials or environment file into the distribution package.
import {readFileSync,existsSync,writeFileSync,mkdirSync} from 'node:fs';
import {join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';

const here=dirname(fileURLToPath(import.meta.url));
const root=existsSync(join(here,'server','defaults.json'))?here:dirname(here);
const [input,out]=process.argv.slice(2);
if(!input||!out)throw Error('Usage: node render.mjs site.local.json output-directory');
const read=path=>JSON.parse(readFileSync(path,'utf8').replace(/^\uFEFF/,''));
const defaults=read(join(root,'server','defaults.json'));
const values=read(input);
const allowed=['site','prefix','service','bind','port','adminUser','appDir','envFile','state'];
if(Object.keys(values).some(k=>!allowed.includes(k)))throw Error('Unexpected site setting; keep credentials in the service environment file');
function field(name,pattern,fallback){
  const value=values[name]??fallback;
  if(typeof value!=='string'||!pattern.test(value))throw Error('Invalid site setting: '+name);
  return value;
}
const site=field('site',/^[a-z0-9][a-z0-9.-]{0,252}$/);
if(!site.includes('.')||site.split('.').some(label=>!label||label.length>63||label.startsWith('-')||label.endsWith('-')))throw Error('Invalid hostname');
const prefix=field('prefix',/^(?:\/[A-Za-z0-9_-]+)+$/,defaults.prefix);
const safeName=/^[a-z][a-z0-9_-]{0,62}$/;
const service=field('service',safeName,defaults.service);
const state=field('state',safeName,service);
const app=field('appDir',/^\/(?:opt|srv)(?:\/[A-Za-z0-9_-][A-Za-z0-9._-]*)+$/,'/opt/'+service);
const envFile=field('envFile',/^\/etc(?:\/[A-Za-z0-9_-][A-Za-z0-9._-]*)+\.env$/,'/etc/'+service+'.env');
const user=field('adminUser',/^[A-Za-z0-9_.-]{1,64}$/,defaults.adminUser);
const port=values.port??defaults.port;
if(!Number.isInteger(port)||port<1024||port>65535)throw Error('Invalid unprivileged port');
const bind=field('bind',/^(127\.0\.0\.1|::1)$/,defaults.host);
const upstream=(bind==='::1'?'[::1]':bind)+':'+port;
const fields={SITE:site,PREFIX:prefix,STATE:state,APP:app,ENV_FILE:envFile,PORT:port,BIND:bind,USER:user,UPSTREAM:upstream};
mkdirSync(out,{recursive:true,mode:0o700});
for(const [template,file] of [['newpc.service',service+'.service'],['newpc.location.conf','location.conf'],['Caddyfile.example','Caddyfile']]){
  const text=readFileSync(join(here,template),'utf8').replaceAll('\r','').replace(/\{\{([A-Z_]+)\}\}/g,(_,key)=>{
    if(!Object.hasOwn(fields,key))throw Error('Unknown template variable');
    return fields[key];
  });
  writeFileSync(join(out,file),text,{flag:'wx',mode:0o600});
}
// A fixed-length list of validated values. No shell source or eval.
writeFileSync(join(out,'settings'),[site,prefix,service,app,envFile,state,upstream,bind,port].join('\n')+'\n',{flag:'wx',mode:0o600});
