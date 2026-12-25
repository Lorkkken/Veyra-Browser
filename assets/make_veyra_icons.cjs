// Generate Veyra icons using only Node's standard library.
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const root = __dirname;
const crcTable = Array.from({length: 256}, (_, n) => {
  for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
  return n >>> 0;
});
function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type), data]);
  let crc = 0xffffffff;
  for (const b of body) crc = crcTable[(crc ^ b) & 255] ^ (crc >>> 8);
  const size = Buffer.alloc(4), end = Buffer.alloc(4);
  size.writeUInt32BE(data.length); end.writeUInt32BE((crc ^ 0xffffffff) >>> 0);
  return Buffer.concat([size, body, end]);
}
function segment(x,y,ax,ay,bx,by) {
  const dx=bx-ax, dy=by-ay, t=Math.max(0,Math.min(1,((x-ax)*dx+(y-ay)*dy)/(dx*dx+dy*dy)));
  return Math.hypot(x-ax-t*dx,y-ay-t*dy);
}
const palettes = [
  [[34,25,66],[74,68,155],[191,178,255]],
  [[56,38,77],[124,83,151],[245,226,255]],
  [[18,41,75],[32,111,144],[159,231,255]],
  [[75,28,69],[157,64,100],[255,195,170]],
  [[13,25,52],[43,65,123],[151,191,255]],
];
function sample(x,y,k) {
  const qx=Math.abs(x-.5)-.5+.22, qy=Math.abs(y-.5)-.5+.22;
  if (Math.hypot(Math.max(qx,0),Math.max(qy,0))+Math.min(Math.max(qx,qy),0)>.22) return null;
  const [a,b,mark]=palettes[k];
  if (Math.min(segment(x,y,.27,.29,.5,.72),segment(x,y,.5,.72,.73,.29))<.045) return mark;
  const t=Math.max(0,Math.min(1,(x+y)/2));
  return a.map((v,i)=>Math.round(v+(b[i]-v)*t));
}
function pixels(n,k) {
  const out=Buffer.alloc(n*n*4), ss=n<=64?4:2;
  for(let y=0;y<n;y++) for(let x=0;x<n;x++) {
    let c=[0,0,0], hits=0;
    for(let j=0;j<ss;j++) for(let i=0;i<ss;i++) {
      const v=sample((x+(i+.5)/ss)/n,(y+(j+.5)/ss)/n,k);
      if(v){ hits++; c=c.map((z,a)=>z+v[a]); }
    }
    const o=(y*n+x)*4;
    if(hits){for(let a=0;a<3;a++)out[o+a]=Math.round(c[a]/hits);out[o+3]=Math.round(255*hits/(ss*ss));}
  }
  return out;
}
function png(n,rgba,height=n) {
  const head=Buffer.alloc(13); head.writeUInt32BE(n,0);head.writeUInt32BE(height,4);head[8]=8;head[9]=6;
  const rows=[];
  for(let y=0;y<height;y++) rows.push(Buffer.from([0]),rgba.subarray(y*n*4,(y+1)*n*4));
  return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',head),chunk('IDAT',zlib.deflateSync(Buffer.concat(rows))),chunk('IEND',Buffer.alloc(0))]);
}
const images=[];
for(const n of [16,24,32,48,64,128,256,512]) {
  const image=png(n,pixels(n,0));
  fs.writeFileSync(path.join(root,n===512?'logo-512.png':'linux/veyra-'+n+'.png'),image);
  if(n<=256)images.push([n,image]);
}
const header=Buffer.alloc(6+16*images.length);header.writeUInt16LE(1,2);header.writeUInt16LE(images.length,4);
let offset=header.length;
images.forEach(([n,data],i)=>{
  const p=6+16*i;header[p]=header[p+1]=n===256?0:n;header.writeUInt16LE(1,p+4);
  header.writeUInt16LE(32,p+6);header.writeUInt32LE(data.length,p+8);header.writeUInt32LE(offset,p+12);offset+=data.length;
});
fs.writeFileSync(path.join(root,'veyra.ico'),Buffer.concat([header,...images.map(v=>v[1])]));
fs.writeFileSync(path.join(root,'window-icons.rgba.z'),zlib.deflateSync(Buffer.concat(palettes.map((_,k)=>pixels(64,k))),{level:9}));
const sprites=palettes.map((_,k)=>pixels(64,k)), strip=[];
for(let y=0;y<64;y++) for(const sprite of sprites) strip.push(sprite.subarray(y*64*4,(y+1)*64*4));
fs.writeFileSync(path.join(root,'../ui/window-icons.png'),png(64*sprites.length,Buffer.concat(strip),64));
