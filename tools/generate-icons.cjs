// Build-time artwork utility only. No runtime dependencies are added to Porta.
// npm install --prefix .verification/v020/tools --ignore-scripts --no-audit --no-fund @resvg/resvg-js@2.6.2 pngjs@7.0.0
// node tools/generate-icons.cjs [.verification/v020/tools]
const fs = require('node:fs');
const path = require('node:path');
const {createRequire} = require('node:module');
const root = path.resolve(__dirname, '..');
const requireTool = createRequire(path.resolve(root, process.argv[2] || '.verification/v020/tools', 'package.json'));
const {Resvg} = requireTool('@resvg/resvg-js');
const {PNG} = requireTool('pngjs');
const out = path.join(root,'assets/icons');
const master = fs.readFileSync(path.join(out,'porta.svg'),'utf8');
function render(svg, size, font = false) {
  return new Resvg(svg, {fitTo:{mode:'width',value:size}, font:{loadSystemFonts:false,
    fontFiles:font ? ['C:/Windows/Fonts/segoeui.ttf','C:/Windows/Fonts/segoeuib.ttf'] : []}}).render().asPng();
}
function rr(x,y,w,h,r) {
  return `M${x+r} ${y}H${x+w-r}Q${x+w} ${y} ${x+w} ${y+r}V${y+h-r}Q${x+w} ${y+h} ${x+w-r} ${y+h}H${x+r}Q${x} ${y+h} ${x} ${y+h-r}V${y+r}Q${x} ${y} ${x+r} ${y}Z`;
}
function small(n) {
  // Optical P: stronger stem/bowl, a wider counter and pixel-aligned equal tiles.
  // Render each size independently; the 1024px PNG is never a resizing source.
  const scale=n/16;
  const tile=n===16?1.75:n===20?2.25:2.75;
  const gap=n===16?1:n===20?1.25:1.5;
  const x=n===16?6:n===20?7.5:9;
  const y=n===16?4.7:n===20?5.9:7.1;
  const tiles=[];
  for(let row=0;row<2;row++)for(let col=0;col<2;col++)tiles.push(`<path d="${rr(x+col*(tile+gap),y+row*(tile+gap),tile,tile,tile*.22)}"/>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${n}" height="${n}" viewBox="0 0 ${n} ${n}">
<title>Porta optical ${n}px</title><defs>
<linearGradient id="bg" x2=".8" y2="1"><stop stop-color="#515A79"/><stop offset=".55" stop-color="#202136"/><stop offset="1" stop-color="#49408A"/></linearGradient>
<linearGradient id="p" x2=".4" y2="1"><stop stop-color="#FFFFFF"/><stop offset="1" stop-color="#CEB6FF"/></linearGradient></defs>
<path d="${rr(.5,.5,n-1,n-1,n*.235)}" fill="url(#bg)" stroke="#9699CD" stroke-width=".5"/>
<path transform="scale(${scale})" fill="url(#p)" fill-rule="evenodd" d="M4.2 2.5H9.1C12 2.5 13.6 4.5 13.6 7.1C13.6 9.8 11.8 11.2 9.3 11.2H5.5V12.7C5.5 13.5 4.5 14.2 3.6 14.3C3.2 14.4 3 14.2 3 13.8V3.8C3 3 3.4 2.5 4.2 2.5Z M5.4 10.1H9.5C11 10.1 11.9 9 11.9 7.1C11.9 5.1 10.9 3.9 9.1 3.9H5.9C5.6 3.9 5.4 4.2 5.4 4.5Z"/>
<g fill="#BBA3FA">${tiles.join('')}</g></svg>`;
}
const sizes=[16,20,24,32,40,48,64,128,256];
const pngs=new Map();
for(const n of sizes){
  const svg=n<=24?small(n):master;
  if(n<=24)fs.writeFileSync(path.join(out,`porta-small-${n}.svg`),svg+'\n');
  const png=render(svg,n);pngs.set(n,png);
  fs.writeFileSync(path.join(out,`porta-${n}.png`),png);
}
fs.writeFileSync(path.join(out,'porta.png'),render(master,1024));
// ICO: individual PNG-compressed 32bpp RGBA entries, all supported since Vista.
const directory=Buffer.alloc(6+16*sizes.length);directory.writeUInt16LE(1,2);directory.writeUInt16LE(sizes.length,4);
let offset=directory.length;
sizes.forEach((n,i)=>{const pos=6+i*16;const png=pngs.get(n);directory[pos]=n===256?0:n;directory[pos+1]=directory[pos];directory.writeUInt16LE(1,pos+4);directory.writeUInt16LE(32,pos+6);directory.writeUInt32LE(png.length,pos+8);directory.writeUInt32LE(offset,pos+12);offset+=png.length;});
fs.writeFileSync(path.join(out,'porta.ico'),Buffer.concat([directory,...pngs.values()]));
const data=n=>'data:image/png;base64,'+(n===1024?fs.readFileSync(path.join(out,'porta.png')):pngs.get(n)).toString('base64');
let body=`<rect width="1440" height="1080" fill="#11131B"/><g font-family="Segoe UI" fill="#ECECF8"><text x="48" y="56" font-size="30" font-weight="700">Porta — P + palette</text><text x="48" y="88" font-size="16" fill="#A9ACBF">Purple standard / vector reconstruction / release candidate artwork</text>`;
body+=`<image x="40" y="126" width="480" height="480" href="${data(1024)}"/><text x="48" y="644" font-size="18">1024px master shown at 480px</text>`;
body+=`<image x="596" y="146" width="256" height="256" href="${data(256)}"/><image x="920" y="208" width="128" height="128" href="${data(128)}"/><image x="1136" y="240" width="64" height="64" href="${data(64)}"/>`;
body+=`<text x="690" y="442" font-size="18">256px</text><text x="952" y="378" font-size="18">128px</text><text x="1148" y="346" font-size="18">64px</text>`;
for(const [row,bg,fg,title] of [[0,'#F3F4F8','#292B3A','Light / actual pixels'],[1,'#202227','#E7E7EF','Dark / actual pixels']]){
 const y=700+row*150;body+=`<rect x="40" y="${y}" width="1360" height="130" rx="14" fill="${bg}"/><text x="62" y="${y+30}" font-size="18" fill="${fg}">${title}</text>`;
 [64,48,40,32,24,20,16].forEach((n,i)=>{const x=350+i*145;body+=`<image x="${x}" y="${y+42}" width="${n}" height="${n}" href="${data(n)}"/><text x="${x}" y="${y+118}" font-size="14" fill="${fg}">${n}px</text>`;});
}
body+=`<text x="596" y="502" font-size="18">Tray simulation / 100%, 125%, 150% / actual pixels</text>`;
for(const [row,bg] of [[0,'#E8E9EE'],[1,'#17191F']]){
 body+=`<rect x="596" y="${524+row*68}" width="760" height="54" rx="8" fill="${bg}"/>`;
 [16,20,24].forEach((n,i)=>body+=`<image x="${620+i*90}" y="${524+row*68+(54-n)/2}" width="${n}" height="${n}" href="${data(n)}"/>`);
}
body+=`<text x="48" y="1044" font-size="16" fill="#A9ACBF">16 / 20 / 24px use optical outlines and separated equal tiles. Transparent outside; no embedded wordmark.</text></g>`;
const preview=`<svg xmlns="http://www.w3.org/2000/svg" width="1440" height="1080" viewBox="0 0 1440 1080">${body}</svg>`;
fs.writeFileSync(path.join(out,'preview.png'),render(preview,1440,true));
// Basic format/transparency verification, without comparing an encoder to itself.
for(const n of [1024,...sizes]){
  const png=PNG.sync.read(n===1024?fs.readFileSync(path.join(out,'porta.png')):pngs.get(n));
  if(png.width!==n||png.height!==n||png.data[3]!==0)throw Error(`Invalid dimensions/transparent corner: ${n}`);
  if(!png.data.some((v,i)=>i%4===3&&v===255))throw Error(`Missing opaque interior: ${n}`);
}
console.log(`Generated master, optical variants, ${sizes.join('/')} ICO and preview.`);
