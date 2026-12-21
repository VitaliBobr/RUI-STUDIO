// Reproducible PNG icons using only Node's standard library.
const fs=require("node:fs"),path=require("node:path"),zlib=require("node:zlib");
function crc32(data) {
  let c=0xffffffff;
  for(const b of data){c^=b;for(let i=0;i<8;i++)c=(c>>>1)^((c&1)?0xedb88320:0);}
  return (c^0xffffffff)>>>0;
}
function chunk(type,data) {
  const name=Buffer.from(type),size=Buffer.alloc(4),crc=Buffer.alloc(4);
  size.writeUInt32BE(data.length);crc.writeUInt32BE(crc32(Buffer.concat([name,data])));
  return Buffer.concat([size,name,data,crc]);
}
function distance(x,y,ax,ay,bx,by) {
  const dx=bx-ax,dy=by-ay,t=Math.max(0,Math.min(1,((x-ax)*dx+(y-ay)*dy)/(dx*dx+dy*dy)));
  return Math.hypot(x-ax-t*dx,y-ay-t*dy);
}
const lines=[[194,158,106,256],[106,256,194,354],[318,158,406,256],[406,256,318,354],[276,150,240,374]];
for(const size of [192,512]) {
  const pixels=Buffer.alloc(size*(1+size*4));
  for(let y=0;y<size;y++)for(let x=0;x<size;x++) {
    const i=y*(1+size*4)+1+x*4;
    const white=lines.some(l=>distance((x+.5)*512/size,(y+.5)*512/size,...l)<12);
    pixels[i]=white?255:48;pixels[i+1]=white?255:85;pixels[i+2]=white?255:207;pixels[i+3]=255;
  }
  const header=Buffer.alloc(13);header.writeUInt32BE(size,0);header.writeUInt32BE(size,4);header[8]=8;header[9]=6;
  const png=Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk("IHDR",header),chunk("IDAT",zlib.deflateSync(pixels)),chunk("IEND",Buffer.alloc(0))]);
  fs.writeFileSync(path.join(__dirname,"icon-"+size+".png"),png);
}
