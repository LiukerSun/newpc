import {createHash, scrypt, timingSafeEqual} from 'node:crypto';
import {promisify} from 'node:util';

const password=process.env.ADMIN_PASSWORD;
const stored=process.env.ADMIN_SCRYPT;
if (stored && !/^[a-f0-9]{32}:[a-f0-9]{64}$/.test(stored)) throw Error('Invalid ADMIN_SCRYPT');
if (!stored && (!password || password.length<16)) throw Error('Set ADMIN_PASSWORD (minimum 16 characters)');
const hash=s=>createHash('sha256').update(s).digest();
const derive=promisify(scrypt);
const auth=stored?null:hash('Basic '+Buffer.from('admin:'+password).toString('base64'));
export async function authorized(header=''){
  if(!stored) return timingSafeEqual(auth,hash(header));
  if(!header.startsWith('Basic ') || header.length>2048) return false;
  const value=Buffer.from(header.slice(6),'base64').toString('utf8');
  if(!value.startsWith('admin:')) return false;
  const [salt,key]=stored.split(':');
  return timingSafeEqual(Buffer.from(key,'hex'),await derive(value.slice(6),salt,32));
}
